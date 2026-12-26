//! Camera ảo cho SYN-CC (SPEC-P04 plan §3.11) và dùng chung cho T-P05-02 (`tools/golden-gen`):
//! - `LutherCie1931`: tổ hợp tuyến tính không âm, khả nghịch của CMF CIE 1931 2°.
//! - `NonLutherGauss`: 3 Gaussian `(μ = 600/540/460 nm, σ = 40/45/35 nm)`.

use literaw_color::ColorError;
use literaw_color::cat::bradford;
use literaw_color::dng::D50_PCS_XYZ;
use literaw_color::primaries::{Mat3, Vec3, mat_inv, mat_mul, mat_vec};

use crate::spectral::{
    CIE_1931_2DEG, IlluminantKind, N_BANDS, PatchSpec, WAVELENGTHS_NM, reflectance_to_xyz,
};

/// Ma trận không âm khả nghịch biến đổi CMF CIE 1931 thành độ nhạy cảm biến Luther (Q ≥ 0).
const LUTHER_MIX: Mat3 = [[0.85, 0.15, 0.00], [0.05, 0.90, 0.05], [0.00, 0.05, 0.95]];

/// Tham số 3 Gaussian của camera phi-Luther (plan §3.11): `(μ_nm, σ_nm)`.
const NONLUTHER_GAUSS_PARAMS: [(f64, f64); 3] = [(600.0, 40.0), (540.0, 45.0), (460.0, 35.0)];

/// Hai camera ảo chuẩn của SPEC-P04.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VirtualCamera {
    LutherCie1931,
    NonLutherGauss,
}

impl VirtualCamera {
    pub const ALL: [Self; 2] = [Self::LutherCie1931, Self::NonLutherGauss];

    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::LutherCie1931 => "luther_cie1931",
            Self::NonLutherGauss => "nonluther_gauss_600_540_460",
        }
    }

    /// Đường cong độ nhạy phổ `Q(λ)` (R, G, B) trên lưới 380–730 nm.
    #[must_use]
    pub fn sensitivities(self) -> [[f64; 3]; N_BANDS] {
        match self {
            Self::LutherCie1931 => std::array::from_fn(|i| mat_vec(&LUTHER_MIX, CIE_1931_2DEG[i])),
            Self::NonLutherGauss => std::array::from_fn(|i| {
                let l = WAVELENGTHS_NM[i];
                NONLUTHER_GAUSS_PARAMS.map(|(mu, sigma)| {
                    let d = (l - mu) / sigma;
                    (-0.5 * d * d).exp()
                })
            }),
        }
    }

    /// Đáp ứng cảm biến tuyến tính cho phản xạ `R(λ)` dưới nguồn sáng `S(λ)`, chuẩn hóa sao cho
    /// phản xạ trắng phẳng `R ≡ 1` có `G = 1.0`.
    #[must_use]
    pub fn response(self, reflectance: &[f64; N_BANDS], spd: &[f64; N_BANDS]) -> Vec3 {
        let q = self.sensitivities();
        let mut white_g = 0.0;
        let mut rgb = [0.0; 3];
        for i in 0..N_BANDS {
            let w = spd[i];
            white_g += w * q[i][1];
            let rs = reflectance[i] * w;
            for c in 0..3 {
                rgb[c] += rs * q[i][c];
            }
        }
        rgb.map(|v| v / white_g)
    }
}

/// Bộ ma trận DNG 2 nguồn sáng (`StdA` = slot 1, `D65` = slot 2) khớp bình phương tối thiểu.
#[derive(Debug, Clone, Copy)]
pub struct FittedDngMatrices {
    pub cm1_stda: Mat3,
    pub cm2_d65: Mat3,
    pub fm1_stda: Mat3,
    pub fm2_d65: Mat3,
    pub illum1_cct: f64,
    pub illum2_cct: f64,
}

/// Giải bình phương tối thiểu `M · src_i ≈ dst_i` → `M = (Σ dst·srcᵀ) · (Σ src·srcᵀ)⁻¹`.
fn fit_3x3(src: &[Vec3], dst: &[Vec3]) -> Result<Mat3, ColorError> {
    let mut a = [[0.0f64; 3]; 3];
    let mut b = [[0.0f64; 3]; 3];
    for (s, d) in src.iter().zip(dst) {
        for r in 0..3 {
            for c in 0..3 {
                a[r][c] += d[r] * s[c];
                b[r][c] += s[r] * s[c];
            }
        }
    }
    Ok(mat_mul(&a, &mat_inv(&b)?))
}

/// Dựng `(CM, FM)` tối ưu bình phương tối thiểu cho một nguồn sáng trên bảng 24 ô.
fn fit_for_illuminant(
    cam: VirtualCamera,
    patches: &[PatchSpec; 24],
    illum: IlluminantKind,
) -> Result<(Mat3, Mat3), ColorError> {
    let spd = illum.spd();
    let white_xyz = illum.white_xyz();
    let cam_rgb: Vec<Vec3> = patches
        .iter()
        .map(|p| cam.response(&p.reflectance, &spd))
        .collect();
    let scene_xyz: Vec<Vec3> = patches
        .iter()
        .map(|p| reflectance_to_xyz(&p.reflectance, &spd))
        .collect();

    // Tối ưu chiều tiến `M_cam_to_xyz · cam ≈ xyz`, sau đó `CM = M_cam_to_xyz⁻¹`.
    let cam_to_xyz = fit_3x3(&cam_rgb, &scene_xyz)?;
    let cm = mat_inv(&cam_to_xyz)?;

    // ForwardMatrix DNG chuẩn: `FM · [1, 1, 1] = D50_PCS_XYZ`.
    let cn = mat_vec(&cm, white_xyz);
    let diag_cn: Mat3 = [[cn[0], 0.0, 0.0], [0.0, cn[1], 0.0], [0.0, 0.0, cn[2]]];
    let cat = bradford(white_xyz, D50_PCS_XYZ)?;
    let fm_raw = mat_mul(&cat, &mat_mul(&cam_to_xyz, &diag_cn));
    let y_sum = fm_raw[1][0] + fm_raw[1][1] + fm_raw[1][2];
    let fm = [0, 1, 2].map(|r| [0, 1, 2].map(|c| fm_raw[r][c] / y_sum));
    Ok((cm, fm))
}

/// Khớp bộ ma trận DNG 2 illuminant (`StdA` 2856 K và `D65` 6504 K) cho `cam`.
///
/// # Errors
/// Trả `ColorError` nếu hệ phương trình suy biến (không xảy ra với 2 camera chuẩn).
pub fn fit_dng_matrices(
    cam: VirtualCamera,
    patches: &[PatchSpec; 24],
) -> Result<FittedDngMatrices, ColorError> {
    let (cm1_stda, fm1_stda) = fit_for_illuminant(cam, patches, IlluminantKind::StdA)?;
    let (cm2_d65, fm2_d65) = fit_for_illuminant(cam, patches, IlluminantKind::D65)?;
    Ok(FittedDngMatrices {
        cm1_stda,
        cm2_d65,
        fm1_stda,
        fm2_d65,
        illum1_cct: IlluminantKind::StdA.cct_k(),
        illum2_cct: IlluminantKind::D65.cct_k(),
    })
}
