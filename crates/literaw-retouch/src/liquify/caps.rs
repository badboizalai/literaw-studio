use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Absolute displacement and safety limits from the R05 contract.
pub mod abs_caps {
    pub const EYE_SIZE: f32 = 0.15;
    pub const EYE_DISTANCE_IOD: f32 = 0.03;
    pub const FACE_WIDTH_W: f32 = 0.05;
    pub const JAW_VLINE_W: f32 = 0.05;
    pub const CHIN_H: f32 = 0.03;
    pub const NOSE_WIDTH: f32 = 0.12;
    pub const NOSE_LENGTH: f32 = 0.06;
    pub const MOUTH_SIZE: f32 = 0.10;
    pub const SMILE_MW: f32 = 0.04;
    pub const ID_DRIFT_MAX: f32 = 0.05; // DEC-081
    pub const JACOBIAN_MIN: f32 = 0.25;
    pub const JACOBIAN_MAX: f32 = 4.0;
    pub const MANUAL_MAX_SHORT_EDGE: f32 = 0.15;
}
/// Trần theo level cho nguồn tự động (DEC-080, DEC-081, spec §6.1): [disp_max_pct (IOD), eye_pct, id_drift].
pub const LEVEL_CAPS: [[f32; 3]; 4] = [
    [0.0, 0.0, 0.0],
    [2.0, 3.0, 0.015],
    [4.0, 5.0, 0.025],
    [5.0, 6.0, 0.035],
];

/// Optional limits for automatic sources (SPEC-R05 §6.1).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Caps {
    pub disp_max_pct: Option<f32>,
    pub eye_pct: Option<f32>,
    pub part_pct: Vec<(String, f32)>,
    pub id_drift: Option<f32>,
}
