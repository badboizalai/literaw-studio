//! Hệ toạ độ mặt và landmark phái sinh (`warp-math.md` §1, `liquify-models.md` §2).
use std::ops::{Add, Mul, Sub};

use literaw_ai::face::{LANDMARK_COUNT, Point3N, regions as r};
use thiserror::Error;

/// `chin` của `regions::NME34` (test đối chiếu); M03 đo `face_h` tới điểm này.
const CHIN: usize = 152;
/// Nửa bề rộng dải quanh trục mũi khi tìm `subnasale`, đơn vị ξ.
const AXIS_HALF: f64 = 0.05;
/// Dải cánh mũi: trên `nose_tip` và dưới `subnasale`, đơn vị η.
pub(super) const ALAR_ABOVE_TIP: f64 = 0.02;
const ALAR_BELOW_SUBNASALE: f64 = 0.01;

/// Điểm hoặc vectơ px.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct V2 {
    pub x: f64,
    pub y: f64,
}

impl V2 {
    #[must_use]
    pub fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    #[must_use]
    pub fn dot(self, o: Self) -> f64 {
        self.x * o.x + self.y * o.y
    }

    #[must_use]
    pub fn norm(self) -> f64 {
        self.x.hypot(self.y)
    }
}

impl Add for V2 {
    type Output = Self;
    fn add(self, o: Self) -> Self {
        Self::new(self.x + o.x, self.y + o.y)
    }
}

impl Sub for V2 {
    type Output = Self;
    fn sub(self, o: Self) -> Self {
        Self::new(self.x - o.x, self.y - o.y)
    }
}

impl Mul<f64> for V2 {
    type Output = Self;
    fn mul(self, k: f64) -> Self {
        Self::new(self.x * k, self.y * k)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum LiquifyError {
    #[error("no landmarks")]
    NoLandmarks,
    #[error("face too small")]
    FaceTooSmall,
    #[error("face cut by frame")]
    FaceCutByFrame,
}

/// Landmark M03 (khung O chuẩn hóa) → px N15 (khung S mức ℓ).
///
/// `oriented_to_source` là `GeomMap::oriented_to_source` (px S mức 0); `level_scale` là tỉ lệ thật
/// của mức pyramid theo từng trục (≈ 1/2^ℓ).
///
/// # Errors
/// [`LiquifyError::FaceCutByFrame`] khi có landmark nằm ngoài ảnh nguồn.
pub fn landmarks_px(
    landmarks: &[Point3N; LANDMARK_COUNT],
    level_scale: [f64; 2],
    oriented_to_source: impl Fn([f64; 2]) -> Option<[f64; 2]>,
) -> Result<Vec<V2>, LiquifyError> {
    landmarks
        .iter()
        .map(|p| {
            oriented_to_source([p.x.into(), p.y.into()])
                .map(|[x, y]| V2::new(x * level_scale[0], y * level_scale[1]))
                .ok_or(LiquifyError::FaceCutByFrame)
        })
        .collect()
}

/// Gốc `c`, trục `x̂` (mắt phải → mắt trái của chủ thể), `ŷ` (về cằm); `w`, `h`, `iod` theo px.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FaceFrame {
    pub c: V2,
    pub x_hat: V2,
    pub y_hat: V2,
    pub w: f64,
    pub h: f64,
    pub iod: f64,
}

impl FaceFrame {
    /// # Errors
    /// [`LiquifyError::NoLandmarks`] khi không đủ 478 điểm; [`LiquifyError::FaceTooSmall`] khi mặt
    /// suy biến (dưới 1 px) hoặc toạ độ không hữu hạn.
    pub fn new(px: &[V2]) -> Result<Self, LiquifyError> {
        if px.len() != LANDMARK_COUNT {
            return Err(LiquifyError::NoLandmarks);
        }
        let at = |i: u16| px[usize::from(i)];
        let c = mean(px, r::FACE_OVAL);
        let eyes = at(r::IRIS_LEFT_CENTER) - at(r::IRIS_RIGHT_CENTER);
        let iod = eyes.norm();
        let w = (at(r::CHEEK_LEFT) - at(r::CHEEK_RIGHT)).norm();
        // FACE_OVAL bắt đầu ở giữa trán, như `face_h` của M03
        let h = (at(r::FACE_OVAL[0]) - px[CHIN]).norm();
        if ![iod, w, h].iter().all(|&d| d.is_finite() && d >= 1.0) {
            return Err(LiquifyError::FaceTooSmall);
        }
        let x_hat = eyes * (1.0 / iod);
        let mut y_hat = V2::new(-x_hat.y, x_hat.x);
        if y_hat.dot(px[CHIN] - c) < 0.0 {
            y_hat = y_hat * -1.0;
        }
        Ok(Self {
            c,
            x_hat,
            y_hat,
            w,
            h,
            iod,
        })
    }

    /// px → (ξ·W, η·H): trục hệ mặt nhưng vẫn theo px, nên khoảng cách đẳng hướng.
    pub(super) fn to_axes(self, p: V2) -> V2 {
        let d = p - self.c;
        V2::new(d.dot(self.x_hat), d.dot(self.y_hat))
    }

    /// px → (ξ, η).
    #[must_use]
    pub fn to_face(&self, p: V2) -> V2 {
        let a = self.to_axes(p);
        V2::new(a.x / self.w, a.y / self.h)
    }

    /// (ξ, η) → px.
    #[must_use]
    pub fn to_px(&self, f: V2) -> V2 {
        self.c + self.x_hat * (f.x * self.w) + self.y_hat * (f.y * self.h)
    }
}

#[allow(clippy::cast_precision_loss)] // vài chục điểm
pub(super) fn mean(pts: &[V2], ids: &[u16]) -> V2 {
    let sum = ids
        .iter()
        .fold(V2::default(), |s, &i| s + pts[usize::from(i)]);
    sum * (1.0 / ids.len() as f64)
}

/// Chỉ số landmark phái sinh R05 (Q10); trái/phải theo chủ thể.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Derived {
    pub chin_tip: u16,
    pub nose_tip: u16,
    pub subnasale: u16,
    pub nose_alar_left: u16,
    pub nose_alar_right: u16,
    pub mouth_corner_left: u16,
    pub mouth_corner_right: u16,
}

impl Derived {
    /// `px` là 478 điểm từ [`landmarks_px`], `landmarks` là landmark M03 tương ứng (lấy z).
    ///
    /// # Errors
    /// [`LiquifyError::NoLandmarks`] khi thiếu điểm hoặc không điểm nào thỏa quy tắc.
    pub fn new(
        frame: &FaceFrame,
        px: &[V2],
        landmarks: &[Point3N; LANDMARK_COUNT],
    ) -> Result<Self, LiquifyError> {
        if px.len() != LANDMARK_COUNT {
            return Err(LiquifyError::NoLandmarks);
        }
        let f: Vec<V2> = px.iter().map(|&p| frame.to_face(p)).collect();
        let at = |i: u16| f[usize::from(i)];

        let nose: Vec<V2> = r::NOSE.iter().map(|&i| at(i)).collect();
        let (mut lo, mut hi) = (nose[0], nose[0]);
        for p in &nose {
            lo = V2::new(lo.x.min(p.x), lo.y.min(p.y));
            hi = V2::new(hi.x.max(p.x), hi.y.max(p.y));
        }
        let in_box = |p: V2| (lo.x..=hi.x).contains(&p.x) && (lo.y..=hi.y).contains(&p.y);
        let all: Vec<u16> = (0u16..).take(LANDMARK_COUNT).collect();
        let nose_tip = highest(
            &all,
            |i| in_box(at(i)),
            |i| -f64::from(landmarks[usize::from(i)].z),
        )?;

        let axis = mean(&f, r::NOSE).x;
        let near_axis = |i| (at(i).x - axis).abs() < AXIS_HALF;
        let subnasale = highest(r::NOSE, near_axis, |i| at(i).y)?;

        let top = at(nose_tip).y - ALAR_ABOVE_TIP;
        let bottom = at(subnasale).y + ALAR_BELOW_SUBNASALE;
        let in_band = |i| (top..=bottom).contains(&at(i).y);
        Ok(Self {
            chin_tip: highest(r::FACE_OVAL, |_| true, |i| at(i).y)?,
            nose_tip,
            subnasale,
            nose_alar_left: highest(r::NOSE, in_band, |i| at(i).x)?,
            nose_alar_right: highest(r::NOSE, in_band, |i| -at(i).x)?,
            mouth_corner_left: highest(r::LIPS_OUTER, |_| true, |i| at(i).x)?,
            mouth_corner_right: highest(r::LIPS_OUTER, |_| true, |i| -at(i).x)?,
        })
    }
}

fn highest(
    ids: &[u16],
    keep: impl Fn(u16) -> bool,
    key: impl Fn(u16) -> f64,
) -> Result<u16, LiquifyError> {
    ids.iter()
        .copied()
        .filter(|&i| keep(i))
        .max_by(|&a, &b| key(a).total_cmp(&key(b)))
        .ok_or(LiquifyError::NoLandmarks)
}
