//! Lấy mẫu khung O từ một mức pyramid qua `GeomMap` (plan §2.2 bước 1, §2.4).
#![allow(clippy::many_single_char_names)] // ký hiệu tọa độ/ma trận theo spec

use literaw_ai::face::FaceError;
use rayon::prelude::*;
use tokio_util::sync::CancellationToken;

use crate::geom::GeomMap;
use crate::pyramid::LinearImage;

pub(super) const MAX_LEVEL: u8 = 4;
/// Chặn chi phí với affine suy biến; ROI hợp lệ (≤ 1,5 × ảnh 65535 px, crop 256) cần ≤ 24.
const MAX_TAPS: u32 = 32;

type Affine = [[f64; 3]; 2];

/// Bước lớn nhất theo hai trục đầu ra: px khung O (độ phân giải gốc) trên mỗi px đầu ra.
pub(super) fn step_px(m: &Affine, [ow, oh]: [f64; 2]) -> f64 {
    let col = |i: usize| (m[0][i] * ow).hypot(m[1][i] * oh);
    col(0).max(col(1))
}

/// Mức nhỏ nhất vẫn có ≥ 1 px nguồn mỗi px đầu ra (cạnh ROI ≥ cạnh crop); không có ⇒ `finest`.
pub(super) fn level_for_step(step: f64, finest: u8) -> u8 {
    // Affine2 là f32: dung sai để bước đúng 2^k không rơi xuống mức mịn hơn.
    (finest..=MAX_LEVEL)
        .rev()
        .find(|&l| step * (1.0 + 1e-6) >= f64::from(1_u32 << l))
        .unwrap_or(finest)
}

pub(super) struct Resample<'a> {
    img: &'a LinearImage,
    map: &'a GeomMap,
    /// Pixel đầu ra → O chuẩn hóa.
    m: Affine,
    /// Nửa pixel gốc (O chuẩn hóa): kẹp về tâm pixel biên.
    half: [f64; 2],
    level_scale: f64,
    /// Box prefilter `taps × taps` khi còn thu nhỏ > 2×.
    taps: u32,
}

impl<'a> Resample<'a> {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // đã kẹp MAX_TAPS
    pub(super) fn new(
        img: &'a LinearImage,
        level: u8,
        map: &'a GeomMap,
        o_size: [f64; 2],
        m: Affine,
    ) -> Self {
        let level_scale = 1.0 / f64::from(1_u32 << level);
        let ratio = step_px(&m, o_size) * level_scale;
        let taps = if ratio > 2.0 {
            (ratio.ceil() as u32).min(MAX_TAPS)
        } else {
            1
        };
        Self {
            img,
            map,
            m,
            half: o_size.map(|n| 0.5 / n),
            level_scale,
            taps,
        }
    }

    /// `f` áp lên RGB linear của từng pixel; hủy được giữa các hàng.
    pub(super) fn run<T: Copy + Default + Send>(
        &self,
        (w, h): (u32, u32),
        cancel: &CancellationToken,
        f: impl Fn([f32; 3]) -> T + Sync,
    ) -> Result<Vec<T>, FaceError> {
        let mut out = vec![T::default(); w as usize * h as usize];
        out.par_chunks_mut((w as usize).max(1))
            .zip(0..h)
            .try_for_each(|(row, y)| {
                if cancel.is_cancelled() {
                    return Err(FaceError::Cancelled);
                }
                for (v, x) in row.iter_mut().zip(0..w) {
                    *v = f(self.pixel(x, y));
                }
                Ok(())
            })?;
        Ok(out)
    }

    #[allow(clippy::cast_possible_truncation)] // trung bình f32 không vượt miền f32
    fn pixel(&self, x: u32, y: u32) -> [f32; 3] {
        let n = f64::from(self.taps);
        let mut sum = [0.0_f64; 3];
        for (j, i) in (0..self.taps).flat_map(|j| (0..self.taps).map(move |i| (j, i))) {
            let at = |p: u32, k: u32| f64::from(p) + (f64::from(k) + 0.5) / n;
            let rgb = self.tap(at(x, i), at(y, j));
            sum.iter_mut().zip(rgb).for_each(|(s, c)| *s += c);
        }
        sum.map(|s| (s / (n * n)) as f32)
    }

    fn tap(&self, x: f64, y: f64) -> [f64; 3] {
        let o: [f64; 2] = std::array::from_fn(|i| {
            let r = &self.m[i];
            let half = self.half[i];
            (r[0] * x + r[1] * y + r[2]).clamp(half, 1.0 - half)
        });
        // `s_auto` giữ biên C trong S tới sai số làm tròn; điểm lọt ra ngoài kéo dần về tâm (kẹp
        // biên). Vẫn ngoài (NaN, méo không bù) ⇒ đen.
        (0..8)
            .find_map(|i| {
                let k = 1.0 - 0.01 * f64::from(i);
                self.map.oriented_to_source(o.map(|v| 0.5 + (v - 0.5) * k))
            })
            .map_or([0.0; 3], |s| self.bilinear(s.map(|v| v * self.level_scale)))
    }

    /// Bilinear ở tọa độ pixel của mức, kẹp biên.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // p ∈ [0, kích thước mức]
    fn bilinear(&self, p: [f64; 2]) -> [f64; 3] {
        let img = self.img;
        let axis = |v: f64, n: u32| {
            let v = (v - 0.5).max(0.0);
            let i = (v as u32).min(n - 1);
            (i as usize, (i + 1).min(n - 1) as usize, v - v.floor())
        };
        let ((x0, x1, fx), (y0, y1, fy)) = (axis(p[0], img.w), axis(p[1], img.h));
        let at = |x: usize, y: usize| &img.data[y * img.w as usize + x];
        let (a, b, c, d) = (at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1));
        std::array::from_fn(|k| {
            let lerp = |p: f32, q: f32, t: f64| f64::from(p) + (f64::from(q) - f64::from(p)) * t;
            let (top, bottom) = (lerp(a[k], b[k], fx), lerp(c[k], d[k], fx));
            top + (bottom - top) * fy
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // TC-UNIT-FACE-001: mức nhỏ nhất có cạnh ROI ≥ cạnh crop
    #[test]
    fn level_choice() {
        for (roi, finest, want) in [
            (100.0, 0, 0),
            (100.0, 1, 1),
            (256.0, 0, 0),
            (511.0, 0, 0),
            (512.0, 0, 1),
            (1024.0, 0, 2),
            (4096.0, 0, 4),
            (60_000.0, 0, 4),
            (f64::NAN, 0, 0),
        ] {
            assert_eq!(level_for_step(roi / 256.0, finest), want, "ROI {roi}");
        }
    }
}
