//! SPEC-M06 T-M06-01 — `HealOp` contract types, serde/schemars, ULID & deterministic seed,
//! and `HealEngine` trait (v1).
//! Clean-room: Pérez et al. 2003; Wexler et al. 2007; Barnes et al. 2009.
//! Frame O is stored per source EXIF orientation; coordinates are normalized per axis,
//! while radius and offset are relative to the long edge `ℓ`.
#![forbid(unsafe_code)]

use schemars::{JsonSchema, generate::SchemaSettings};
use serde::{Deserialize, Serialize};

/// Maximum number of `HealOp` entries per image (REQ-M06-01, REQ-M06-16, Q9).
pub const MAX_OPS: usize = 1_000;
/// Maximum spot/stroke radius in units of long edge `ℓ` (REQ-M06-16).
pub const MAX_RADIUS_L: f32 = 0.25;
/// Maximum Remove target bounding-box fraction of source image area (REQ-M06-16, Q9).
pub const MAX_REMOVE_AREA_FRAC: f32 = 0.25;
/// Maximum number of `lrs1:` stroke strings per `HealShape::Stroke` (`heal.schema.json`).
pub const MAX_STROKES_PER_OP: usize = 64;
/// Maximum length in bytes of one `lrs1:` stroke string (`heal.schema.json`).
pub const MAX_STROKE_STR_LEN: usize = 32_768;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum HealMode {
    Heal,
    Clone,
    Remove,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RemoveEngine {
    Classic,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum HealShape {
    /// Circular spot: center in normalized frame O `[0, 1]²`, radius in units of `ℓ`.
    Spot { c: [f32; 2], r: f32 },
    /// Brush strokes: M01 `lrs1:` encoded strings, radius in units of `ℓ`.
    Stroke { strokes: Vec<String>, r: f32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SourcePicked {
    Auto,
    Manual,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HealSource {
    /// Offset `source - target` in frame O normalized by `ℓ` (resolution-independent).
    pub offset: [f32; 2],
    pub picked: SourcePicked,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HealOp {
    /// ULID (`^[0-7][0-9A-HJKMNP-TV-Z]{25}$`).
    pub id: String,
    pub mode: HealMode,
    pub shape: HealShape,
    /// Feather percentage `0..=100`.
    pub feather: f32,
    /// Opacity `0..=1`.
    pub opacity: f32,
    pub enabled: bool,
    /// Required for `Heal`/`Clone`; forbidden for `Remove`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<HealSource>,
    /// Required for `Remove`; forbidden for `Heal`/`Clone`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine: Option<RemoveEngine>,
}

/// Linear f32 RGB ROI image (3 interleaved channels) in the node's input color space.
#[derive(Clone, Debug, PartialEq)]
pub struct RoiImage {
    pub w: u32,
    pub h: u32,
    pub px: Vec<f32>,
}

/// Target alpha mask (`feather profile × opacity`), same dimensions as the ROI.
#[derive(Clone, Debug, PartialEq)]
pub struct RoiAlpha {
    pub w: u32,
    pub h: u32,
    pub a: Vec<f32>,
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum HealError {
    #[error("invalid argument: {path}: {reason}")]
    InvalidArg {
        path: String,
        reason: String,
        max: Option<f64>,
    },
    #[error("cancelled")]
    Cancelled,
    #[error("out of memory")]
    Oom,
}

pub struct SourcePickParams<'a> {
    pub op_id: &'a str,
    pub center_px: [f32; 2],
    pub radius_px: f32,
    /// Forbidden regions (other ops' targets, M04 `protect`), `alpha >= 0.5` = forbidden.
    pub forbidden: Option<&'a RoiAlpha>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PoissonParams {
    pub rel_tol: f64,
    pub max_vcycles: u32,
}

impl Default for PoissonParams {
    fn default() -> Self {
        Self {
            rel_tol: 1e-4,
            max_vcycles: 20,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClassicInpaintParams {
    pub patch: u32,
    pub coarse_hole_r: u32,
    pub em_iters_coarse: u32,
    pub em_iters_fine: u32,
    pub pm_iters: u32,
    pub gamma: f32,
    pub block: u32,
}

impl Default for ClassicInpaintParams {
    fn default() -> Self {
        Self {
            patch: 7,
            coarse_hole_r: 3,
            em_iters_coarse: 10,
            em_iters_fine: 4,
            pm_iters: 4,
            gamma: 1.3,
            block: 64,
        }
    }
}

pub trait CancelToken {
    fn is_cancelled(&self) -> bool;
}

/// Pure engine API shared with SPEC-R02 (REQ-M06-18).
pub trait HealEngine {
    /// Picks a deterministic source offset in pixels for `Heal`/`Clone`.
    ///
    /// # Errors
    /// [`HealError::InvalidArg`] (e.g. `no_source`), [`HealError::Cancelled`], or [`HealError::Oom`].
    fn pick_source(
        &self,
        img: &RoiImage,
        p: &SourcePickParams<'_>,
        cancel: &dyn CancelToken,
    ) -> Result<[f32; 2], HealError>;

    /// Applies direct alpha-blended clone from `offset_px`.
    ///
    /// # Errors
    /// [`HealError::InvalidArg`] or [`HealError::Oom`].
    fn clone(
        &self,
        img: &RoiImage,
        alpha: &RoiAlpha,
        offset_px: [f32; 2],
    ) -> Result<RoiImage, HealError>;

    /// Applies Dirichlet Poisson heal from `offset_px`.
    ///
    /// # Errors
    /// [`HealError::InvalidArg`], [`HealError::Cancelled`], or [`HealError::Oom`].
    fn heal(
        &self,
        img: &RoiImage,
        alpha: &RoiAlpha,
        offset_px: [f32; 2],
        p: &PoissonParams,
        cancel: &dyn CancelToken,
    ) -> Result<RoiImage, HealError>;

    /// Applies deterministic multi-scale exemplar removal (`classic`).
    ///
    /// # Errors
    /// [`HealError::InvalidArg`], [`HealError::Cancelled`], or [`HealError::Oom`].
    fn remove_classic(
        &self,
        img: &RoiImage,
        hole: &RoiAlpha,
        op_id: &str,
        p: &ClassicInpaintParams,
        cancel: &dyn CancelToken,
    ) -> Result<RoiImage, HealError>;
}

/// Checks whether `s` matches the ULID pattern `^[0-7][0-9A-HJKMNP-TV-Z]{25}$` (`heal.schema.json`).
#[must_use]
pub fn is_valid_ulid(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 26 {
        return false;
    }
    if !(b'0'..=b'7').contains(&b[0]) {
        return false;
    }
    b[1..].iter().all(|&c| {
        matches!(
            c,
            b'0'..=b'9' | b'A'..=b'H' | b'J'..=b'K' | b'M'..=b'N' | b'P'..=b'T' | b'V'..=b'Z'
        )
    })
}

/// Derives the deterministic 32-byte seed from `op.id` (REQ-M06-01, REQ-M06-03/06/08).
#[must_use]
pub fn op_seed(id: &str) -> [u8; 32] {
    *blake3::hash(id.as_bytes()).as_bytes()
}

/// Draft 2020-12 JSON Schema for [`HealOp`] generated via `schemars`.
#[must_use]
pub fn heal_op_schema_json() -> String {
    let schema = SchemaSettings::draft2020_12()
        .into_generator()
        .into_root_schema_for::<HealOp>();
    let mut out = serde_json::to_string_pretty(&schema).unwrap_or_default();
    out.push('\n');
    out
}
