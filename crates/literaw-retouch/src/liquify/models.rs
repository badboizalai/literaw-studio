//! Mô hình dịch `d_i(t)` của 9 slider và tập điều khiển (`liquify-models.md` §2–3).
use std::f64::consts::{PI, TAU};

use literaw_ai::face::regions as r;

use super::abs_caps as cap;
use super::field::{ELLIPSE, smoothstep};
use super::frame::{ALAR_ABOVE_TIP, mean};
use super::{Derived, FaceFrame, LiquifyFaceParams, V2};

/// Neo trên elip r = 0,95.
const RING: u8 = 24;
const RING_R: f64 = 0.95;

/// Cặp điều khiển `p → q = p + d`, px; neo có `q = p`.
/// Thứ tự: các landmark của [`control_ids`], rồi 24 neo elip.
#[derive(Debug, Clone, PartialEq)]
pub struct ControlSet {
    pub p: Vec<V2>,
    pub q: Vec<V2>,
}

/// Chỉ số landmark điều khiển, tăng dần, không trùng.
#[must_use]
pub fn control_ids(derived: &Derived) -> Vec<u16> {
    let mut ids = [
        r::FACE_OVAL,
        r::EYE_LEFT,
        r::EYE_RIGHT,
        r::BROW_LEFT,
        r::BROW_RIGHT,
        r::NOSE,
        r::LIPS_OUTER,
        r::LIPS_INNER,
        r::IRIS_LEFT_RING,
        r::IRIS_RIGHT_RING,
        &[r::IRIS_LEFT_CENTER, r::IRIS_RIGHT_CENTER, derived.nose_tip],
    ]
    .concat();
    ids.sort_unstable();
    ids.dedup();
    ids
}

/// Tập điều khiển cho các slider của một mặt. `px` là 478 landmark đã dùng để dựng `frame` và
/// `derived`.
#[must_use]
pub fn controls(
    frame: &FaceFrame,
    px: &[V2],
    derived: &Derived,
    params: &LiquifyFaceParams,
) -> ControlSet {
    let model = Model::new(frame, px, derived, params);
    let (mut p, mut q): (Vec<V2>, Vec<V2>) = control_ids(derived)
        .into_iter()
        .map(|i| {
            let (p, d) = (px[usize::from(i)], model.shift(i));
            (p, p + frame.x_hat * d.x + frame.y_hat * d.y)
        })
        .unzip();
    for k in 0..RING {
        let (s, c) = (f64::from(k) * TAU / f64::from(RING)).sin_cos();
        let anchor = frame.to_px(V2::new(RING_R * ELLIPSE.x * c, RING_R * ELLIPSE.y * s));
        p.push(anchor);
        q.push(anchor);
    }
    ControlSet { p, q }
}

/// Mọi toạ độ và độ dài ở đây là px theo trục hệ mặt ([`FaceFrame::to_axes`]).
struct Model<'a> {
    params: &'a LiquifyFaceParams,
    frame: &'a FaceFrame,
    nose_tip: u16,
    pts: Vec<V2>,
    eye_y: f64,
    chin_y: f64,
    /// Độ rộng viền mặt tại τ = 0,5 và τ = 0,8; khoảng `subnasale` → `chin_tip`.
    face_w: f64,
    jaw_w: f64,
    chin_len: f64,
    /// Trục mũi ξ_n, đỉnh sống mũi, cạnh trên dải cánh mũi, L_n.
    nose_x: f64,
    nose_top: f64,
    alar_top: f64,
    nose_len: f64,
    /// Khóe miệng trái, phải.
    corners: [V2; 2],
}

/// Độ rộng vòng `FACE_OVAL` tại cao độ `y`, px theo trục hệ mặt.
fn contour_width(pts: &[V2], y: f64) -> f64 {
    let (mut lo, mut hi) = (f64::MAX, f64::MIN);
    for (k, &a) in r::FACE_OVAL.iter().enumerate() {
        let b = r::FACE_OVAL[(k + 1) % r::FACE_OVAL.len()];
        let (a, b) = (pts[usize::from(a)], pts[usize::from(b)]);
        if (a.y <= y) != (b.y <= y) {
            let x = a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y);
            (lo, hi) = (lo.min(x), hi.max(x));
        }
    }
    (hi - lo).max(0.0)
}

/// Giá trị slider → t ∈ [−1, 1].
fn t(slider: i8) -> f64 {
    f64::from(slider) / 100.0
}

impl<'a> Model<'a> {
    fn new(
        frame: &'a FaceFrame,
        px: &[V2],
        derived: &Derived,
        params: &'a LiquifyFaceParams,
    ) -> Self {
        let pts: Vec<V2> = px.iter().map(|&p| frame.to_axes(p)).collect();
        let at = |i: u16| pts[usize::from(i)];
        let tip = at(derived.nose_tip);
        let eye_y = f64::midpoint(at(r::IRIS_LEFT_CENTER).y, at(r::IRIS_RIGHT_CENTER).y);
        let chin = at(derived.chin_tip);
        let width = |tau: f64| contour_width(&pts, eye_y + tau * (chin.y - eye_y));
        let brows = (mean(&pts, r::BROW_LEFT) + mean(&pts, r::BROW_RIGHT)) * 0.5;
        Self {
            params,
            frame,
            nose_tip: derived.nose_tip,
            eye_y,
            chin_y: chin.y,
            face_w: width(0.5),
            jaw_w: width(0.8),
            chin_len: (chin - at(derived.subnasale)).norm(),
            nose_x: mean(&pts, r::NOSE).x,
            nose_top: r::NOSE.iter().map(|&i| at(i).y).fold(f64::MAX, f64::min),
            alar_top: tip.y - ALAR_ABOVE_TIP * frame.h,
            nose_len: (tip - brows).norm(),
            corners: [derived.mouth_corner_left, derived.mouth_corner_right].map(at),
            pts,
        }
    }

    /// `d_i` theo (x̂, ŷ).
    fn shift(&self, i: u16) -> V2 {
        let mut d = self.eyes(i);
        if r::FACE_OVAL.contains(&i) {
            d = d + self.contour(i);
        }
        if r::NOSE.contains(&i) || i == self.nose_tip {
            d = d + self.nose(i);
        }
        if r::LIPS_OUTER.contains(&i) || r::LIPS_INNER.contains(&i) {
            d = d + self.mouth(i);
        }
        d
    }

    fn eyes(&self, i: u16) -> V2 {
        for (lid, centre, ring, out) in [
            (r::EYE_LEFT, r::IRIS_LEFT_CENTER, r::IRIS_LEFT_RING, 1.0),
            (r::EYE_RIGHT, r::IRIS_RIGHT_CENTER, r::IRIS_RIGHT_RING, -1.0),
        ] {
            if i == centre || lid.contains(&i) || ring.contains(&i) {
                let arm = self.pts[usize::from(i)] - self.pts[usize::from(centre)];
                let apart =
                    f64::from(cap::EYE_DISTANCE_IOD) * t(self.params.eye_distance) * self.frame.iod;
                return arm * (f64::from(cap::EYE_SIZE) * t(self.params.eye_size))
                    + V2::new(out * apart, 0.0);
            }
        }
        V2::default()
    }

    /// `face_width`, `jaw_vline`, `chin`; trọng số bằng 0 tại τ = 0 nên viền trên tầm mắt là neo.
    fn contour(&self, i: u16) -> V2 {
        let p = self.pts[usize::from(i)];
        let tau = ((p.y - self.eye_y) / (self.chin_y - self.eye_y)).clamp(0.0, 1.0);
        let jaw = t(self.params.jaw_vline)
            * smoothstep(0.4, 0.75, tau)
            * (1.0 - smoothstep(0.92, 1.0, tau));
        let wide = f64::from(cap::FACE_WIDTH_W) * t(self.params.face_width) * (PI * tau).sin();
        let chin = f64::from(cap::CHIN_LC) * t(self.params.chin) * smoothstep(0.85, 1.0, tau);
        V2::new(
            p.x.signum() * (wide * self.face_w - f64::from(cap::JAW_VLINE_W) * jaw * self.jaw_w),
            chin * self.chin_len - 0.01 * jaw * self.frame.h,
        )
    }

    fn nose(&self, i: u16) -> V2 {
        let p = self.pts[usize::from(i)];
        let mut d = V2::default();
        if r::NOSE.contains(&i) {
            let down = ((p.y - self.nose_top) / (self.alar_top - self.nose_top)).clamp(0.0, 1.0);
            d.x = f64::from(cap::NOSE_WIDTH)
                * t(self.params.nose_width)
                * (p.x - self.nose_x)
                * (0.3 + 0.7 * down);
        }
        if p.y > self.alar_top {
            d.y = f64::from(cap::NOSE_LENGTH) * t(self.params.nose_length) * self.nose_len;
        }
        d
    }

    fn mouth(&self, i: u16) -> V2 {
        let p = self.pts[usize::from(i)];
        let [left, right] = self.corners;
        let m_w = (left - right).norm();
        let centre = f64::midpoint(left.x, right.x);
        let stretch = f64::from(cap::MOUTH_SIZE) * t(self.params.mouth_size);
        let mut d = V2::new(stretch * (p.x - centre), 0.0);
        for (corner, out) in [(left, 1.0), (right, -1.0)] {
            let near = 1.0 - smoothstep(0.0, 0.25 * m_w, (p - corner).norm());
            let k = t(self.params.smile) * m_w * near;
            d = d + V2::new(0.01 * out * k, -f64::from(cap::SMILE_MW) * k);
        }
        d
    }
}
