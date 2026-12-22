//! Mô hình distortion/TCA/vignette và chuẩn hóa bán kính (REQ-P10-03/04/05/07, T-P10-07).
//! Clean-room: công thức từ SPEC-P10 (tài liệu công khai lensfun), không đọc mã lensfun.

use super::{DistortionModel, TcaModel, VignetteModel};

impl DistortionModel {
    /// r_d^s = r_u + s·(r_d(r_u) − r_u), s = lens.distortion/100 ∈ [0, 2].
    #[must_use]
    pub fn eval(&self, r_u: f64, s: f64) -> f64 {
        let r = r_u;
        let r_d = match *self {
            Self::None => r,
            Self::Ptlens { a, b, c } => r * (((a * r + b) * r + c) * r + 1.0 - a - b - c),
            Self::Poly3 { k1 } => r * (1.0 - k1 + k1 * r * r),
            Self::Poly5 { k1, k2 } => {
                let r2 = r * r;
                r * (1.0 + r2 * (k1 + k2 * r2))
            }
        };
        r + s * (r_d - r)
    }

    /// d r_d^s / d r_u.
    #[must_use]
    pub fn deriv(&self, r_u: f64, s: f64) -> f64 {
        let r = r_u;
        let d = match *self {
            Self::None => 1.0,
            Self::Ptlens { a, b, c } => {
                ((4.0 * a * r + 3.0 * b) * r + 2.0 * c) * r + 1.0 - a - b - c
            }
            Self::Poly3 { k1 } => 1.0 - k1 + 3.0 * k1 * r * r,
            Self::Poly5 { k1, k2 } => {
                let r2 = r * r;
                1.0 + r2 * (3.0 * k1 + 5.0 * k2 * r2)
            }
        };
        1.0 + s * (d - 1.0)
    }
}

impl TcaModel {
    /// [r_R, r_B] cho bán kính r_u của kênh G (tham chiếu). `None` (cũng là `lens.ca = false`) ⇒ [r_u, r_u].
    #[must_use]
    pub fn eval(&self, r_u: f64) -> [f64; 2] {
        let r = r_u;
        let poly = |[b, c, v]: [f64; 3]| r * ((b * r + c) * r + v);
        match *self {
            Self::None => [r, r],
            Self::Linear { k_r, k_b } => [k_r * r, k_b * r],
            Self::Poly3 { r: cr, b: cb } => [poly(cr), poly(cb)],
        }
    }
}

impl VignetteModel {
    /// pa: V(r) = 1 + k1 r² + k2 r⁴ + k3 r⁶, r theo R_n_vig.
    #[must_use]
    pub fn eval(&self, r: f64) -> f64 {
        let [k1, k2, k3] = self.k;
        let r2 = r * r;
        1.0 + r2 * (k1 + r2 * (k2 + r2 * k3))
    }
}

/// (R_n, R_n_vig) theo Q-P10-01 (chờ xác minh ảnh thật V-P10-Q01):
/// R_n = (diag_cam_px/2)·(cf_cam/cf_cal)/√(1 + a_cal²), R_n_vig = (diag_cam_px/2)·(cf_cam/cf_cal).
#[must_use]
pub fn radius_norm(w_px: f64, h_px: f64, cf_camera: f64, cf_calib: f64, a_cal: f64) -> (f64, f64) {
    let vig = w_px.hypot(h_px) / 2.0 * cf_camera / cf_calib;
    (vig / a_cal.hypot(1.0), vig)
}
