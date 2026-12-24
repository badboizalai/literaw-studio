//! SPEC-P10 optics (N02, N17) — khung kiểu theo contract `geom_types.rs` (DEC-012).
//! Parser DB lensfun, khớp lens và nội suy nằm ở các task sau (T-P10-03…).
//! Clean-room: công thức từ tài liệu công khai lensfun; DB XML là dữ liệu tách rời.

pub mod autoca;
pub mod db;
pub mod interp;
mod matcher;
pub mod models;
pub mod resolve;

pub const OPTICS_IMPL: &str = "opt-v1.0";

#[derive(Clone, Debug, PartialEq)]
pub enum DistortionModel {
    None,
    /// r_d = r_u(a r³ + b r² + c r + 1 − a − b − c)
    Ptlens {
        a: f64,
        b: f64,
        c: f64,
    },
    /// r_d = r_u(1 − k1 + k1 r²)
    Poly3 {
        k1: f64,
    },
    /// r_d = r_u(1 + k1 r² + k2 r⁴)
    Poly5 {
        k1: f64,
        k2: f64,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum TcaModel {
    None,
    Linear {
        k_r: f64,
        k_b: f64,
    },
    /// (b, c, v): r_c = r_u(b r² + c r + v)
    Poly3 {
        r: [f64; 3],
        b: [f64; 3],
    },
}

/// pa: V = 1 + k1 r² + k2 r⁴ + k3 r⁶
#[derive(Clone, Debug, PartialEq)]
pub struct VignetteModel {
    pub k: [f64; 3],
}

#[derive(Clone, Debug)]
pub struct CalibDistortion {
    pub focal: f64,
    pub model: DistortionModel,
}

#[derive(Clone, Debug)]
pub struct CalibTca {
    pub focal: f64,
    pub model: TcaModel,
}

#[derive(Clone, Debug)]
pub struct CalibVignette {
    pub focal: f64,
    pub aperture: f64,
    pub distance: f64,
    pub model: VignetteModel,
}

#[derive(Clone, Debug)]
pub struct LensProfile {
    /// "lf:<maker>/<model>"
    pub id: String,
    pub maker: String,
    pub model: String,
    pub mounts: Vec<String>,
    pub crop_factor: f64,
    /// mặc định 1,5
    pub calib_aspect: f64,
    pub focal_range: (f64, f64),
    pub aperture_min: Option<f64>,
    pub distortion: Vec<CalibDistortion>,
    pub tca: Vec<CalibTca>,
    pub vignetting: Vec<CalibVignette>,
}

#[derive(Debug, thiserror::Error)]
pub enum LensDbError {
    #[error("db file invalid: {0}")]
    Invalid(String),
    #[error("db file too large")]
    TooLarge,
}

/// Truy vấn khớp lens ánh xạ từ SPEC-P01 `ImageMeta`. `distance_m` là `None` ở 1.0 ⇒ `1/d = 0` (∞).
#[derive(Clone, Debug)]
pub struct ExifLensQuery {
    pub cam_maker: String,
    pub cam_model: String,
    pub lens_model: Option<String>,
    pub focal_mm: Option<f64>,
    pub focal35_mm: Option<f64>,
    pub aperture: Option<f64>,
    pub distance_m: Option<f64>,
}

#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
    specta::Type,
)]
#[serde(rename_all = "snake_case")]
pub enum LensMatchReason {
    Exact,
    Token,
    CompactFixedLens,
    Manual,
}

#[derive(
    Clone, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema, specta::Type,
)]
#[serde(rename_all = "camelCase")]
pub struct LensMatch {
    pub profile_id: String,
    pub display_name: String,
    pub score: f32,
    pub reason: LensMatchReason,
}

/// Hệ số đã nội suy cho ảnh hiện tại.
#[derive(Clone, Debug)]
pub struct LensResolved {
    pub distortion: DistortionModel,
    pub tca: TcaModel,
    pub vignette: Option<VignetteModel>,
    /// R_n = (diag_cam_px / 2)·(cf_cam / cf_cal) / sqrt(1 + a_cal²) — Q-P10-01 (xác minh ở S-P10-1).
    pub r_norm_px: f64,
    /// R_n_vig = (diag_cam_px / 2)·(cf_cam / cf_cal) — Q-P10-01 (xác minh ở S-P10-1).
    pub r_norm_vig_px: f64,
    /// lens.distortion/100
    pub s_dist: f64,
    /// lens.vignette/100
    pub v_vig: f64,
    pub s_auto: f64,
}
