//! Contract SPEC-P10 — Optics & Geometry. Kiểu Rust là nguồn (DEC-012).
//! Vị trí: `crates/literaw-core/src/optics/` (Q-P10-08), `crates/literaw-core/src/geom/`,
//! `crates/literaw-core/src/nodes/{lens_vignette,geometry}.rs`; IPC ở `crates/literaw-app/src/ipc/geom.rs`
//! (re-export `pub` command trong `ipc::commands`, `specta::Type`, không dùng `u64`/`i64` — DEC-162).
//! Clean-room: công thức mô hình từ tài liệu công khai lensfun (không đọc mã); DB XML CC-BY-SA 3.0 đọc như dữ liệu.

pub const OPTICS_IMPL: &str = "opt-v1.0";
pub const GEOM_IMPL: &str = "geo-v1.0";

pub struct GeomConsts;
impl GeomConsts {
    pub const MATCH_THRESHOLD: f32 = 0.8;
    pub const MATCH_TIE_EPS: f32 = 0.02;
    pub const CROP_TOLERANCE: f32 = 0.96;
    pub const PERSPECTIVE_MAX_DEG: f64 = 30.0; // chốt Q-P10-06 (UX rà soát trước khi mở cờ geom.perspective)
    pub const DEFAULT_F35_MM: f64 = 28.0;      // chốt Q-P10-06
    pub const DIAG_35MM: f64 = 43.27;
    pub const VIGNETTE_GAIN_MIN: f32 = 0.125;
    pub const VIGNETTE_GAIN_MAX: f32 = 8.0;
    pub const AUTO_CA_RANGE: (f32, f32) = (0.998, 1.002);
    pub const AUTO_CA_STEP: f32 = 1e-5;
    pub const NEWTON_MAX_ITERS: u32 = 8;
    pub const NEWTON_TOL_PX: f64 = 1e-4;
    pub const W_MIN: f64 = 1e-3;
    pub const LANCZOS_A: f32 = 3.0;
    pub const LANCZOS_MAX_RADIUS_PX: f32 = 12.0;
    pub const FIT_EDGE_SAMPLES: u32 = 64;
    pub const DB_MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;
}

#[derive(Clone, Debug, PartialEq)]
pub enum DistortionModel {
    None,
    Ptlens { a: f64, b: f64, c: f64 }, // r_d = r_u(a r³ + b r² + c r + 1 − a − b − c)
    Poly3 { k1: f64 },                 // r_d = r_u(1 − k1 + k1 r²)
    Poly5 { k1: f64, k2: f64 },        // r_d = r_u(1 + k1 r² + k2 r⁴)
}
impl DistortionModel {
    /// r_u → r_d (không méo → méo). s ∈ [0,2]: r_u + s(r_d − r_u).
    pub fn eval(&self, _r_u: f64, _s: f64) -> f64 { unimplemented!() }
    pub fn deriv(&self, _r_u: f64, _s: f64) -> f64 { unimplemented!() }
}

#[derive(Clone, Debug, PartialEq)]
pub enum TcaModel {
    None,
    Linear { k_r: f64, k_b: f64 },
    Poly3 { r: [f64; 3], b: [f64; 3] }, // (b, c, v): r_c = r_u(b r² + c r + v)
}

#[derive(Clone, Debug, PartialEq)]
pub struct VignetteModel { pub k: [f64; 3] } // pa: V = 1 + k1 r² + k2 r⁴ + k3 r⁶

#[derive(Clone, Debug)]
pub struct CalibDistortion { pub focal: f64, pub model: DistortionModel }
#[derive(Clone, Debug)]
pub struct CalibTca { pub focal: f64, pub model: TcaModel }
#[derive(Clone, Debug)]
pub struct CalibVignette { pub focal: f64, pub aperture: f64, pub distance: f64, pub model: VignetteModel }

#[derive(Clone, Debug)]
pub struct LensProfile {
    pub id: String,              // "lf:<maker>/<model>"
    pub maker: String,
    pub model: String,
    pub mounts: Vec<String>,
    pub crop_factor: f64,
    pub calib_aspect: f64,       // mặc định 1,5
    pub focal_range: (f64, f64),
    pub aperture_min: Option<f64>,
    pub distortion: Vec<CalibDistortion>,
    pub tca: Vec<CalibTca>,
    pub vignetting: Vec<CalibVignette>,
}

#[derive(Debug, thiserror::Error)]
pub enum LensDbError {
    #[error("db file invalid: {0}")] Invalid(String),
    #[error("db file too large")] TooLarge,
}

pub struct LensDb { /* profiles + chỉ mục camera/mount */ }
impl LensDb {
    /// REQ-P10-01: thư mục dữ liệu + thư mục người dùng; tệp hỏng bị bỏ (log).
    pub fn load(_dirs: &[std::path::PathBuf]) -> (Self, Vec<(std::path::PathBuf, LensDbError)>) { unimplemented!() }
    pub fn find(&self, _exif: &ExifLensQuery) -> Option<LensMatch> { unimplemented!() }
    pub fn list_for_mount(&self, _mount: Option<&str>) -> Vec<(String, String)> { unimplemented!() }
}

/// Truy vấn khớp lens ánh xạ từ `SPEC-P01` `ImageMeta` (`make`, `model`, `lens.model`,
/// `exposure.{focal_mm, focal_35mm, f_number}`). `distance_m` là `None` ở 1.0 ⇒ `1/d = 0` (∞).
pub struct ExifLensQuery {
    pub cam_maker: String,
    pub cam_model: String,
    pub lens_model: Option<String>,
    pub focal_mm: Option<f64>,
    pub focal35_mm: Option<f64>,
    pub aperture: Option<f64>,
    pub distance_m: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum LensMatchReason {
    Exact,
    Token,
    CompactFixedLens,
    Manual,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct LensMatch { pub profile_id: String, pub display_name: String, pub score: f32, pub reason: LensMatchReason }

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
    pub s_dist: f64,          // lens.distortion/100
    pub v_vig: f64,           // lens.vignette/100
    pub s_auto: f64,
}

/// Nhóm D4. m = ma trận ±1 (hoán vị) trên tọa độ tâm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Orientation { pub m: [[i8; 2]; 2] }
impl Orientation {
    pub fn from_exif(_o: u8) -> Self { unimplemented!() } // 1..=8; khác ⇒ 1
    pub fn compose(self, _other: Self) -> Self { unimplemented!() }
    pub fn inverse(self) -> Self { unimplemented!() }
    pub fn swaps_axes(self) -> bool { self.m[0][0] == 0 }
    pub fn det(self) -> i8 { self.m[0][0] * self.m[1][1] - self.m[0][1] * self.m[1][0] }
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct CropRect { pub x: f64, pub y: f64, pub w: f64, pub h: f64, pub angle_deg: f64 }

/// Kiểu IPC SPEC-P10 (đặt trong `crates/literaw-app/src/ipc/geom.rs`, không chứa `u64`/`i64` — DEC-162).
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct GeomMapRequest { pub session_id: String, pub points: Vec<[f64; 2]> }

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct GeomMapResponse { pub points: Vec<Option<[f64; 2]>> }

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct GeomRotateRequest { pub session_id: String, pub delta: u16, pub flip_h: bool, pub flip_v: bool }

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct GeomFitCropRequest { pub session_id: String, pub aspect: Option<f64> }

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct LensListRequest { pub session_id: String, pub mount: Option<String>, pub query: Option<String> }

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct LensProfileItem { pub profile_id: String, pub display_name: String }

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct LensListResponse { pub profiles: Vec<LensProfileItem> }

/// Bản đồ tổng hợp S ↔ C ↔ O ↔ P ↔ V (plan §2.2).
/// `out_size` là kích thước đầu ra cuối cùng đã tính `out_scale` từ resize P12 (DEC-046, Q-P10-09).
pub struct GeomMap {
    pub src_size: (u32, u32),
    pub out_size: (u32, u32),
    pub out_scale: f64,
    pub lens: Option<LensResolved>,
    pub orient: Orientation,
    pub h: [[f64; 3]; 3],
    pub h_inv: [[f64; 3]; 3],
    pub crop: CropRect,
}
impl GeomMap {
    /// V → S (kênh G); None nếu không hợp lệ.
    pub fn view_to_source(&self, _v: [f64; 2]) -> Option<[f64; 2]> { unimplemented!() }
    /// V → S cho từng kênh (TCA).
    pub fn view_to_source_rgb(&self, _v: [f64; 2]) -> Option<[[f64; 2]; 3]> { unimplemented!() }
    /// S → V (Newton cho distortion); None nếu ngoài vùng hợp lệ hoặc không hội tụ.
    pub fn source_to_view(&self, _s: [f64; 2]) -> Option<[f64; 2]> { unimplemented!() }
    /// O (chuẩn hóa 0..1, "sau lens, trước crop") ↔ S — cho mask/AI (M01/M03).
    pub fn oriented_to_source(&self, _o: [f64; 2]) -> Option<[f64; 2]> { unimplemented!() }
    pub fn source_to_oriented(&self, _s: [f64; 2]) -> Option<[f64; 2]> { unimplemented!() }
    /// REQ-P10-16: bao nguồn cho tile đầu ra (+ halo đầu ra), đơn vị pixel S.
    pub fn source_bbox(&self, _out_rect: [u32; 4], _halo_out: u32) -> [i64; 4] { unimplemented!() }
    /// Hệ số co giãn cục bộ nhỏ nhất (Jacobian) tại điểm V.
    pub fn local_scale(&self, _v: [f64; 2]) -> f64 { unimplemented!() }
}

/// REQ-P10-12.
pub fn output_size(_crop: &CropRect, _aspect: &str, _o_size: (u32, u32)) -> (u32, u32) { unimplemented!() }
/// REQ-P10-13.
pub fn fit_crop(_map: &GeomMap, _aspect_ratio: f64) -> CropRect { unimplemented!() }
/// REQ-P10-09.
pub fn rotate_crop(_crop: &CropRect, _from: Orientation, _to: Orientation) -> CropRect { unimplemented!() }
/// REQ-P10-18: điểm trong khung P (px) → θ (độ).
pub fn straighten_from_line(_p1: [f64; 2], _p2: [f64; 2], _current_deg: f64) -> f64 { unimplemented!() }

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct VignetteParamsGpu {
    pub center: [f32; 2],   // 0  tâm S (px)
    pub r_norm: f32,        // 8
    pub v: f32,             // 12
    pub k: [f32; 4],        // 16 (k1,k2,k3,_)
    pub enabled: u32,       // 32
    pub _pad: [u32; 3],     // 36
}
const _: () = assert!(core::mem::size_of::<VignetteParamsGpu>() == 48);

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct WarpParamsGpu {
    pub crop_center: [f32; 2],   // 0   khung P (px)
    pub crop_half: [f32; 2],     // 8
    pub out_size: [f32; 2],      // 16
    pub cos_t: f32,              // 24
    pub sin_t: f32,              // 28
    pub h_inv: [[f32; 4]; 3],    // 32  mat3x3 (cột, đệm 16 B) → 48 B
    pub orient_inv: [f32; 4],    // 80  ma trận 2×2 (a,b,c,d) P/O → C
    pub o_center: [f32; 2],      // 96
    pub c_center: [f32; 2],      // 104
    pub dist_coef: [f32; 4],     // 112 (a,b,c,_) | (k1,_,_,_) | (k1,k2,_,_)
    pub tca_r: [f32; 4],         // 128 (b,c,v,_) | (k,_,_,_)
    pub tca_b: [f32; 4],         // 144
    pub r_norm: f32,             // 160
    pub dist_s: f32,             // 164
    pub s_auto: f32,             // 168
    pub dist_model: u32,         // 172 0 none,1 ptlens,2 poly3,3 poly5
    pub tca_model: u32,          // 176 0 none,1 linear,2 poly3
    pub filter: u32,             // 180 0 bilinear,1 lanczos3
    pub support: f32,            // 184 bán kính Lanczos tối đa (px S)
    pub src_w_h: u32,            // 188 (W_S | H_S << 16) — chỉ để kẹp biên; >65535 ⇒ dùng textureDimensions
}
const _: () = assert!(core::mem::size_of::<WarpParamsGpu>() == 192);
