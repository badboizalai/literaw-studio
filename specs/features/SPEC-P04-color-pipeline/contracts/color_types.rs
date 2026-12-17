//! SPEC-P04 — Phác thảo kiểu màu. Status: Draft.
//! Vị trí: crates/literaw-color (thuần CPU, không wgpu) + crates/literaw-core/src/nodes/{color_base,output,rgb_input}.rs
//! Tham số người dùng: DevelopParams.profile {id, intensity} (SPEC-P02) — KHÔNG thêm trường.

use std::sync::Arc;
use bytemuck::{Pod, Zeroable};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub type Mat3 = [[f64; 3]; 3];      // dựng ma trận ở f64
pub type Mat3f = [[f32; 3]; 3];     // ép f32 MỘT lần, dùng chung CPU ref + GPU
pub type Xy = [f64; 2];

// ───────────────────────────── Không gian & white ─────────────────────────────
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RgbSpace { Rec2020, Srgb, DisplayP3, AdobeRgbCompatible, ProPhoto }
impl RgbSpace {
    pub fn primaries(self) -> ([Xy; 3], Xy) { unimplemented!() }      // plan §3.1
    pub fn to_xyz(self) -> Mat3 { unimplemented!() }                    // P·diag(P⁻¹·W)
    pub fn white_xyz(self) -> [f64; 3] { unimplemented!() }
}
pub const WORKING: RgbSpace = RgbSpace::Rec2020;                        // DEC-019, REQ-P04-01
pub const WORKING_SPACE_ID: &str = "rec2020_linear";                    // RenderCtx.working_space (P02)

pub fn bradford(src_white_xyz: [f64; 3], dst_white_xyz: [f64; 3]) -> Mat3 { unimplemented!() }
pub fn xy_to_xyz(xy: Xy) -> [f64; 3] { unimplemented!() }

// ───────────────────────────── CCT (dùng chung SPEC-P05) ─────────────────────────────
/// xy trên locus Planck tại T (K), T ∈ [1667, 100000]; Duv theo CIE 1960 uv, dương = trên locus (xanh lá).
pub fn planck_xy(t_k: f64) -> Xy { unimplemented!() }
pub fn xy_from_cct_duv(t_k: f64, duv: f64) -> Xy { unimplemented!() }
pub fn cct_duv_from_xy(xy: Xy) -> (f64, f64) { unimplemented!() }       // Robertson/iterative; test round-trip ≤ 1 K tại 2000–20000 K

// ───────────────────────────── Camera model (REQ-P04-04..07) ─────────────────────────────
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DngMatrices {
    pub cm: [Option<Mat3>; 2],          // XYZ → camera
    pub fm: [Option<Mat3>; 2],          // camera cân bằng → XYZ D50
    pub illum_cct: [Option<f64>; 2],    // từ EXIF LightSource
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MatrixSource { Dcp, DngTags, LibRawCamXyz }

/// Mô hình màu camera đã giải quyết cho 1 ảnh + profile; hash vào cache key N06 (plan §5).
pub struct CameraColorModel {
    pub source: MatrixSource,
    pub mats: DngMatrices,
    pub dcp: Option<Arc<Dcp>>,
    pub profile: Arc<LrProfile>,
    pub hash: [u8; 32],
}
impl CameraColorModel {
    pub fn resolve(raw_color: &literaw_raw::ColorData, profile: &ProfileId, store: &ProfileStore) -> Result<Self, ColorError> { unimplemented!() }
    /// Trọng số mired g(T) (REQ-P04-04).
    pub fn weight(&self, t_k: f64) -> f64 { unimplemented!() }
    /// Camera neutral (G = 1) cho white xy.
    pub fn neutral_for_xy(&self, xy: Xy) -> [f64; 3] { unimplemented!() }
    /// Neutral → xy (lặp ≤ 30, |Δ| < 1e-7) (REQ-P04-05). Trả (xy, converged).
    pub fn xy_for_neutral(&self, cn: [f64; 3]) -> (Xy, bool) { unimplemented!() }
    /// Ma trận cho dữ liệu ĐÃ cân bằng → Rec.2020 (REQ-P04-06).
    pub fn cam_to_work(&self, white_xy: Xy) -> Mat3 { unimplemented!() }
}

// ───────────────────────────── DCP (REQ-P04-09..11) ─────────────────────────────
#[derive(Debug, Clone)]
pub struct HsmTable { pub hue_divs: u16, pub sat_divs: u16, pub val_divs: u16, pub srgb_gamma_v: bool, pub data: Vec<[f32; 3]> /* ΔH°, Sscale, Vscale */ }
#[derive(Debug, Clone)]
pub struct Dcp {
    pub unique_camera_model: String, pub profile_name: String, pub copyright: Option<String>,
    pub mats: DngMatrices,
    pub hsm: [Option<HsmTable>; 2], pub look: Option<HsmTable>,
    pub embed_policy: u32,              // 0 allow copy, 1 embed if used, 2 never, 3 no restrictions
    pub baseline_exposure_offset: f32,  // cộng vào base EV (SPEC-P05)
    pub file_hash: [u8; 32],
}
pub struct DcpLimits { pub max_bytes: usize /* 8 MiB */, pub max_hue: u16 /* 90 */, pub max_sat: u16 /* 30 */, pub max_val: u16 /* 30 */, pub max_ifd_entries: u16 /* 64 */ }
pub fn parse_dcp(bytes: &[u8], lim: &DcpLimits) -> Result<Dcp, ColorError> { unimplemented!() }   // fuzz target `dcp_parse`

// ───────────────────────────── Profile (.lrprofile.json) ─────────────────────────────
/// Giá trị hợp lệ theo pattern P02 `profile.id`; Q-P04-03 đã chốt `camera_matrix` thay `adobe_standard`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema, specta::Type)]
pub struct ProfileId(pub String);   // "camera_matrix" | "vn_neutral" | "camera_<x>" | "dcp:<hex16..64>"

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct LrProfile { /* xem contracts/lrprofile.schema.json */ pub id: ProfileId, pub name_key: String, pub base_ev_offset: f32 }

pub struct ProfileStore { /* builtin + %APPDATA%/LiteRAW/profiles/{dcp,lrprofile} ; cache Arc theo hash */ }

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ProfileInfo { pub id: ProfileId, pub name_key: Option<String>, pub display_name: Option<String> /* DCP: ProfileName */, pub source: String, pub camera_match: bool, pub has_look: bool }

// IPC (SPEC-F04 bổ sung):
// #[tauri::command] async fn dev_list_profiles(session_id: String) -> IpcResult<Vec<ProfileInfo>>;
// #[tauri::command] async fn profile_import_dcp(path: String) -> IpcResult<ProfileId>;   // E_INVALID_ARG{path:"dcp", reason} → common.error.profile_invalid

// ───────────────────────────── Output (REQ-P04-12..14) ─────────────────────────────
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TargetKind { Srgb = 1, DisplayP3 = 2, AdobeRgbCompatible = 3, Rec2020 = 4, IccLut = 5 }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BitDepth { U8, U16, F32 }
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct OutputTarget { pub kind: TargetKind, pub icc_hash: Option<[u8; 16]>, pub bits: BitDepth, pub dither: bool }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PreviewTarget { Srgb, DisplayP3, DisplayIcc /* chỉ native surface */ }

pub struct Lut3d { pub size: u32 /* 33 | 65 */, pub data: Vec<[half::f16; 4]> }
pub struct IccTransformCache { /* LRU 8: (src_hash, dst_hash, intent, size) → Arc<Lut3d> */ }
impl IccTransformCache {
    /// moxcms: nguồn = Rec.2020 display-linear (profile tổng hợp), đích = ICC; relcol, BPC tắt; bake lattice mã hóa sRGB-TRC.
    pub fn get_or_bake(&self, dst_icc: &[u8], size: u32) -> Result<Arc<Lut3d>, ColorError> { unimplemented!() }
}
/// Bytes ICC nhúng khi export (REQ-P04-21) — sinh bởi dự án.
pub fn icc_bytes_for(kind: TargetKind) -> Result<Vec<u8>, ColorError> { unimplemented!() }

// ───────────────────────────── Gamut ─────────────────────────────
#[derive(Debug, Clone, Copy)]
pub struct CompressConsts { pub t: f32 /* 0.80 */, pub l: f32 /* 1.20 */, pub p: f32 /* 1.2 */, pub s: f32 /* dẫn xuất */ }
pub fn gamut_compress(rgb: [f32; 3], k: &CompressConsts) -> [f32; 3] { unimplemented!() }
pub fn gamut_map_oklab(y_disp_r2020: [f32; 3], to_target: &Mat3f, knee: f32 /* 0.9 */, iters: u32 /* 8 */) -> [f32; 3] { unimplemented!() }

// ───────────────────────────── Đo (REQ-P04-16) ─────────────────────────────
pub mod measure {
    /// Sharma 2005; TC-UNIT-COLOR-010.
    pub fn delta_e_2000(lab1: [f64; 3], lab2: [f64; 3]) -> f64 { unimplemented!() }
    /// MT-0: Lab D50 từ working (k = hệ số phơi sáng đã khớp).
    pub fn mt0(x_work: [f32; 3], k: f32) -> [f64; 3] { unimplemented!() }
    /// MT-1: DRT v1 → XYZ D65 → Bradford D50 → Lab (không clip sRGB).
    pub fn mt1(x_work: [f32; 3]) -> [f64; 3] { unimplemented!() }
    /// MT-1cam: camera-native → ×wb_as_shot → cam_to_work(camera_matrix) → mt1 (cho SPEC-P03).
    pub fn mt1_cam(rgb_cam: [f32; 3], wb_as_shot: [f32; 3], cam_to_work: &super::Mat3f) -> [f64; 3] { unimplemented!() }
    pub struct DeStats { pub mean: f64, pub p95: f64, pub p99: f64, pub max: f64, pub count: usize }
    pub fn image_stats(a: &[[f64; 3]], b: &[[f64; 3]], mask: Option<&[bool]>) -> DeStats { unimplemented!() }
}

// ───────────────────────────── GPU uniform (khớp color_uniforms.wgsl) ─────────────────────────────
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct ColorBaseParamsGpu {   // size 224 — test offset bằng naga reflect (TC-UNIT-COLOR-024)
    pub wb_mul: [f32; 4],
    pub cam_to_work: [[f32; 4]; 3],        // mat3x3<f32> = 3 cột vec3 đệm 16 B
    pub work_to_prophoto: [[f32; 4]; 3],
    pub prophoto_to_work: [[f32; 4]; 3],
    pub hsm_dims: [u32; 4], pub look_dims: [u32; 4],
    pub hsm_blend: f32, pub intensity: f32,
    pub gc_t: f32, pub gc_l: f32, pub gc_p: f32, pub gc_s: f32,
    pub flags: u32, pub _pad: u32,
}

#[derive(Debug, thiserror::Error)]
pub enum ColorError {
    #[error("dcp invalid: {0}")] DcpInvalid(&'static str),
    #[error("icc invalid: {0}")] IccInvalid(String),
    #[error("singular matrix")] Singular,
    #[error("profile not found")] ProfileNotFound,
}
