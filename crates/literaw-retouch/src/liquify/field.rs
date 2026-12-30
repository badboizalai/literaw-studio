//! Trường dịch ngược trên lưới hệ mặt và falloff (`warp-math.md` §1–2).
use super::mls::{MlsMode, mls_offset};
use super::{ControlSet, FaceFrame, V2};

/// Số nút mỗi cạnh; cố định nên trường độc lập độ phân giải.
pub const GRID_N: u16 = 65;
/// Bán trục elip ảnh hưởng, đơn vị (ξ, η).
pub(super) const ELLIPSE: V2 = V2 { x: 1.1, y: 0.9 };

/// `u(v) = (b(v) − v)·φ(r)` tại các nút, px theo trục ảnh; hàng theo `ŷ`, cột theo `x̂`.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldGrid {
    pub frame: FaceFrame,
    pub n: u16,
    pub u: Vec<[f32; 2]>,
}

/// `φ(r) = 1 − smoothstep(0,75; 1,0; r)`.
#[must_use]
pub fn falloff(r: f64) -> f64 {
    1.0 - smoothstep(0.75, 1.0, r)
}

pub(super) fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// ε = (0,002·W)².
#[must_use]
pub fn epsilon(frame: &FaceFrame) -> f64 {
    (0.002 * frame.w).powi(2)
}

/// `u(v)` tại một điểm px bất kỳ; 0 khi r ≥ 1.
#[must_use]
pub fn displacement(frame: &FaceFrame, c: &ControlSet, mode: MlsMode, v: V2) -> V2 {
    let f = frame.to_face(v);
    let phi = falloff((f.x / ELLIPSE.x).hypot(f.y / ELLIPSE.y));
    if phi == 0.0 {
        return V2::default();
    }
    mls_offset(&c.q, &c.p, v, epsilon(frame), mode) * phi
}

/// Giải trường trên lưới 65². Chưa kiểm gập hay nhận diện (REQ-R05-07/08).
#[must_use]
pub fn solve(frame: &FaceFrame, c: &ControlSet, mode: MlsMode) -> FieldGrid {
    let at = |k: u16| 2.0 * f64::from(k) / f64::from(GRID_N - 1) - 1.0;
    let mut u = Vec::with_capacity(usize::from(GRID_N).pow(2));
    for j in 0..GRID_N {
        for i in 0..GRID_N {
            let node = frame.to_px(V2::new(at(i) * ELLIPSE.x, at(j) * ELLIPSE.y));
            let d = displacement(frame, c, mode, node);
            #[allow(clippy::cast_possible_truncation)] // contract lưu f32
            u.push([d.x as f32, d.y as f32]);
        }
    }
    FieldGrid {
        frame: *frame,
        n: GRID_N,
        u,
    }
}
