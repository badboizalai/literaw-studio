//! SPEC-P02 T-P02-01/-04 — `DevelopParams` (params/2): typed sections, `defaults_for`,
//! `validate`, sparse JSON, canonical bytes and `params_hash`.
mod canonical;
mod sparse;
mod validate;

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use canonical::{StepTable, canonical_bytes, canonical_bytes_at, params_hash, params_hash_all};
pub use validate::ParamError;

/// Schema revision (REQ-P02-03); distinct from the runtime `paramsVersion`.
pub const PARAMS_SCHEMA_VERSION: u32 = 2;

/// Source kind decides which defaults apply (REQ-P02-22, Q-P02-09).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SourceKind {
    Raw,
    Rgb,
}

macro_rules! str_enum {
    ($(#[$m:meta])* $name:ident { $($(#[$vm:meta])* $v:ident),+ $(,)? }) => {
        $(#[$m])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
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

/// Declares a section struct that is `#[serde(default, deny_unknown_fields)]` with explicit defaults.
macro_rules! section {
    ($(#[$m:meta])* $name:ident { $($f:ident : $t:ty = $d:expr),* $(,)? }) => {
        $(#[$m])*
        #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
        #[serde(default, deny_unknown_fields)]
        pub struct $name { $(pub $f: $t),* }
        impl Default for $name { fn default() -> Self { Self { $($f: $d),* } } }
    };
}

section!(Wb {
    mode: WbMode = WbMode::AsShot,
    temp_k: u16 = 5500,
    tint: i16 = 0
});
section!(Profile {
    id: String = "vn_neutral".into(),
    intensity: i16 = 100
});
section!(Exposure {
    ev: f32 = 0.0,
    hl_reconstruct: HlReconstruct = HlReconstruct::Opposed
});
section!(Tone {
    highlights: i16 = 0,
    shadows: i16 = 0,
    whites: i16 = 0,
    blacks: i16 = 0,
    contrast: i16 = 0,
    method: ToneMethod = ToneMethod::Auto
});
section!(Parametric {
    highlights: i16 = 0,
    lights: i16 = 0,
    darks: i16 = 0,
    shadows: i16 = 0,
    splits: [f32; 3] = [0.25, 0.5, 0.75]
});
section!(Curve {
    rgb: CurvePoints = vec![],
    r: CurvePoints = vec![],
    g: CurvePoints = vec![],
    b: CurvePoints = vec![],
    parametric: Parametric = Parametric::default(),
    lift_blacks: i16 = 0
});
section!(Presence {
    texture: i16 = 0,
    clarity: i16 = 0,
    dehaze: i16 = 0,
    skin_protect: bool = true
});
section!(HslBand {
    h: i16 = 0,
    s: i16 = 0,
    l: i16 = 0
});
section!(Hsl {
    red: HslBand = HslBand::default(),
    orange: HslBand = HslBand::default(),
    yellow: HslBand = HslBand::default(),
    green: HslBand = HslBand::default(),
    aqua: HslBand = HslBand::default(),
    blue: HslBand = HslBand::default(),
    purple: HslBand = HslBand::default(),
    magenta: HslBand = HslBand::default()
});
section!(Wheel {
    h: i16 = 0,
    s: i16 = 0,
    l: i16 = 0
});
section!(Grading {
    shadows: Wheel = Wheel::default(),
    mids: Wheel = Wheel::default(),
    highlights: Wheel = Wheel::default(),
    global: Wheel = Wheel::default(),
    blending: i16 = 50,
    balance: i16 = 0
});
section!(Look { lut_id: Option<String> = None, amount: i16 = 100, skin_protect: i16 = 0, film_sim: Option<String> = None, skin_protect_scope: SkinProtectScope = SkinProtectScope::Lut });
section!(Denoise {
    luma: i16 = 0,
    luma_detail: i16 = 50,
    chroma: i16 = 25,
    mode: DenoiseMode = DenoiseMode::Classic,
    ai_strength: i16 = 50
});
section!(Sharpen {
    amount: i16 = 40,
    radius: f32 = 1.0,
    detail: i16 = 25,
    mask: i16 = 0
});
section!(Lens {
    enable: bool = true,
    profile_id: String = "auto".into(),
    distortion: i16 = 100,
    vignette: i16 = 100,
    ca: bool = true
});
section!(Crop {
    x: f32 = 0.0,
    y: f32 = 0.0,
    w: f32 = 1.0,
    h: f32 = 1.0,
    angle: f32 = 0.0,
    aspect: Aspect = Aspect::Original
});
section!(Perspective {
    v: i16 = 0,
    h: i16 = 0,
    rotate: f32 = 0.0,
    scale: i16 = 100
});
section!(Geometry {
    crop: Crop = Crop::default(),
    rotate: u16 = 0,
    flip_h: bool = false,
    perspective: Perspective = Perspective::default()
});
section!(Grain {
    amount: i16 = 0,
    size: i16 = 25,
    roughness: i16 = 50
});
section!(EffVignette {
    amount: i16 = 0,
    midpoint: i16 = 50,
    feather: i16 = 50,
    roundness: i16 = 0
});
section!(Glow {
    amount: i16 = 0,
    radius: i16 = 30,
    threshold: i16 = 70
});
section!(Halation {
    amount: i16 = 0,
    radius: i16 = 40
});
section!(Effects {
    grain: Grain = Grain::default(),
    vignette: EffVignette = EffVignette::default(),
    glow: Glow = Glow::default(),
    halation: Halation = Halation::default()
});
section!(Demosaic {
    method: DemosaicMethod = DemosaicMethod::Auto
});
section!(RetouchEnvelope { layers: Vec<Value> = vec![] });
section!(AiFace {
    group_mode: bool = false,
    max_landmark_faces: i16 = 16
});
section!(AiParsing {
    max_parse_faces: i16 = 8,
    capability: Capability = Capability::Auto
});
section!(Ai {
    face: AiFace = AiFace::default(),
    parsing: AiParsing = AiParsing::default()
});
section!(HealEnvelope { ops: Vec<Value> = vec![] });

/// Develop parameters (params/2). `Default` = RAW defaults; use [`DevelopParams::defaults_for`].
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DevelopParams {
    pub wb: Wb,
    pub profile: Profile,
    pub exposure: Exposure,
    pub tone: Tone,
    pub curve: Curve,
    pub presence: Presence,
    pub hsl: Hsl,
    pub vibrance: i16,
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
