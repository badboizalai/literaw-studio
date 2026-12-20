//! SPEC-P10 phối cảnh (REQ-P10-10, plan §2.8): đồng nhất O → P và nghịch đảo (f64).
#![allow(clippy::many_single_char_names)] // ký hiệu ma trận theo spec

use super::GeomConsts;
use crate::params::Perspective;

/// Ma trận 3×3 theo hàng.
type Mat = [[f64; 3]; 3];

/// `h`: khung O → P (px); `h_inv`: P → O.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Homography {
    pub h: [[f64; 3]; 3],
    pub h_inv: [[f64; 3]; 3],
}

impl Homography {
    pub const IDENTITY: Self = {
        let i = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        Self { h: i, h_inv: i }
    };
}

/// `enabled` là cờ tính năng `geom.perspective`; tắt ⇒ đồng nhất.
///
/// Chuẩn hóa `H[2][2] = 1` làm ở tọa độ gốc tại tâm (w tâm ảnh = 1, luôn dương), trước khi
/// bọc `T_c`: w tại pixel (0, 0) có thể ≤ 0 với ống siêu rộng nên không dùng làm mẫu số được.
#[must_use]
pub fn perspective_homography(
    p: &Perspective,
    o_size: (u32, u32),
    focal_35mm: Option<f64>,
    enabled: bool,
) -> Homography {
    if !enabled {
        return Homography::IDENTITY;
    }
    let (width, height) = (f64::from(o_size.0), f64::from(o_size.1));
    let f35 = focal_35mm
        .filter(|f| f.is_finite() && *f > 0.0)
        .unwrap_or(GeomConsts::DEFAULT_F35_MM);
    let f = f35 / GeomConsts::DIAG_35MM * width.hypot(height);

    let angle = |x: i16| (GeomConsts::PERSPECTIVE_MAX_DEG * f64::from(x) / 100.0).to_radians();
    let (sa, ca) = angle(p.v).sin_cos();
    let (sb, cb) = angle(p.h).sin_cos();
    let (sp, cp) = f64::from(p.rotate).to_radians().sin_cos();
    let rx = [[1.0, 0.0, 0.0], [0.0, ca, -sa], [0.0, sa, ca]];
    let ry = [[cb, 0.0, sb], [0.0, 1.0, 0.0], [-sb, 0.0, cb]];
    let rz = [[cp, -sp, 0.0], [sp, cp, 0.0], [0.0, 0.0, 1.0]];
    let r = mul(&rz, &mul(&ry, &rx));
    let rt: Mat = std::array::from_fn(|i| std::array::from_fn(|j| r[j][i]));

    let sigma = f64::from(p.scale) / 100.0;
    let diag = |x: f64, z: f64| [[x, 0.0, 0.0], [0.0, x, 0.0], [0.0, 0.0, z]];
    let shift = |x: f64, y: f64| [[1.0, 0.0, x], [0.0, 1.0, y], [0.0, 0.0, 1.0]];
    let (k, k_inv) = (diag(f, 1.0), diag(1.0 / f, 1.0));
    let tc = shift(width / 2.0, height / 2.0);
    let tc_inv = shift(-width / 2.0, -height / 2.0);

    // w tại tâm = R[2][2] = cos α · cos β.
    let n = r[2][2];
    let h = [tc, diag(sigma, 1.0), k, r, k_inv, tc_inv]
        .iter()
        .fold(diag(1.0, 1.0), |a, b| mul(&a, b));
    let h_inv = [tc, k, rt, k_inv, diag(1.0 / sigma, 1.0), tc_inv]
        .iter()
        .fold(diag(1.0, 1.0), |a, b| mul(&a, b));
    Homography {
        h: h.map(|row| row.map(|x| x / n)),
        h_inv: h_inv.map(|row| row.map(|x| x * n)),
    }
}

/// Ánh xạ điểm qua `h` hoặc `h_inv`; `None` nếu vượt chân trời (`w ≤ 1e-3`).
#[must_use]
pub fn map_point(m: &[[f64; 3]; 3], p: [f64; 2]) -> Option<[f64; 2]> {
    let [x, y, w] = m.map(|r| r[0] * p[0] + r[1] * p[1] + r[2]);
    (w > GeomConsts::W_MIN).then(|| [x / w, y / w])
}

fn mul(a: &Mat, b: &Mat) -> Mat {
    std::array::from_fn(|i| std::array::from_fn(|j| (0..3).map(|k| a[i][k] * b[k][j]).sum()))
}
