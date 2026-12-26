//! SPEC-P05 T-P05-11 — Fast Guided Filter CPU (He, Sun, Tang 2010/2013; He & Sun 2015), plan §4.2.
//!
//! Dùng chung cho N08 (Tone vùng tự dẫn), N10 Clarity (tự dẫn) và N10 Dehaze (dẫn chéo).
//! Box filter dùng tổng chạy `f64` theo hàng (kẹp biên) và song song rayon từng hàng độc lập
//! để đảm bảo xác định theo số luồng (plan §12, TC-INT-PIPE-012).

use rayon::prelude::*;

use crate::ops::pyramid::Plane;

/// Bán kính tối đa ở lưới giảm mẫu (`r_s ≤ 16` để khớp shared memory GPU `box_h`/`box_v`, plan §4.2).
pub const MAX_BOX_RADIUS_SUBSAMPLED: f32 = 16.0;

/// Sàn epsilon tránh chia cho 0 khi đầu vào truyền `eps <= 0`.
const EPS_FLOOR: f64 = 1e-12;

/// Lưới hệ số fast-guided toàn ảnh `(ā, b̄)` (cache key `"N08coef"` / `"N10clar"`, plan §4.2, §11).
#[derive(Debug, Clone, PartialEq)]
pub struct GuidedCoefGrid {
    pub s: u32,
    pub w: u32,
    pub h: u32,
    pub ab: Vec<[f32; 2]>,
}

impl GuidedCoefGrid {
    /// Truy cập ô `(gx, gy)` trên lưới hệ số.
    #[must_use]
    pub fn at(&self, gx: usize, gy: usize) -> [f32; 2] {
        self.ab[gy * self.w as usize + gx]
    }

    /// Lấy mẫu song tuyến `(ā, b̄)` tại toạ độ pixel toàn ảnh `(full_x, full_y)` (kẹp biên).
    ///
    /// Căn tâm texel khớp `textureSampleLevel` với `ClampToEdge` trên GPU:
    /// `u = (full_x + 0,5) / s − 0,5`.
    #[must_use]
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    pub fn sample_ab(&self, full_x: usize, full_y: usize) -> [f32; 2] {
        if self.w == 0 || self.h == 0 || self.ab.is_empty() {
            return [0.0, 0.0];
        }
        let max_x = self.w as usize - 1;
        let max_y = self.h as usize - 1;
        if self.s <= 1 {
            return self.at(full_x.min(max_x), full_y.min(max_y));
        }
        let s = f64::from(self.s);
        let fx = ((full_x as f64 + 0.5) / s - 0.5).clamp(0.0, max_x as f64);
        let fy = ((full_y as f64 + 0.5) / s - 0.5).clamp(0.0, max_y as f64);
        let x0 = fx.floor() as usize;
        let y0 = fy.floor() as usize;
        let x1 = (x0 + 1).min(max_x);
        let y1 = (y0 + 1).min(max_y);
        let tx = (fx - x0 as f64) as f32;
        let ty = (fy - y0 as f64) as f32;

        let c00 = self.at(x0, y0);
        let c10 = self.at(x1, y0);
        let c01 = self.at(x0, y1);
        let c11 = self.at(x1, y1);

        let w00 = (1.0 - tx) * (1.0 - ty);
        let w10 = tx * (1.0 - ty);
        let w01 = (1.0 - tx) * ty;
        let w11 = tx * ty;
        [
            c00[0] * w00 + c10[0] * w10 + c01[0] * w01 + c11[0] * w11,
            c00[1] * w00 + c10[1] * w10 + c01[1] * w01 + c11[1] * w11,
        ]
    }

    /// Tính lớp nền `B(x) = ↑bilinear(ā)(x)·guide(x) + ↑bilinear(b̄)(x)`.
    #[must_use]
    pub fn eval_base(&self, full_x: usize, full_y: usize, guide_val: f32) -> f32 {
        let [a, b] = self.sample_ab(full_x, full_y);
        a * guide_val + b
    }

    /// Tính lớp nền khi dịch exposure thuần `delta_ev`: `b̄' = b̄ + (1 − ā)·Δ ⇒ B' = B + Δ` (plan §10.1).
    #[must_use]
    pub fn eval_base_shifted(
        &self,
        full_x: usize,
        full_y: usize,
        guide_val: f32,
        delta_ev: f32,
    ) -> f32 {
        let [a, b] = self.sample_ab(full_x, full_y);
        a * guide_val + (b + (1.0 - a) * delta_ev)
    }

    /// Trả lưới hệ số đã dịch exposure `Δ`: `ā' = ā`, `b̄' = b̄ + (1 − ā)·Δ` (plan §10.1).
    #[must_use]
    pub fn shift_exposure(&self, delta_ev: f32) -> Self {
        let ab = self
            .ab
            .iter()
            .map(|&[a, b]| [a, b + (1.0 - a) * delta_ev])
            .collect();
        Self {
            s: self.s,
            w: self.w,
            h: self.h,
            ab,
        }
    }

    /// Áp lưới hệ số lên toàn bộ mặt phẳng `guide`.
    #[must_use]
    pub fn apply_plane(&self, guide: &Plane) -> Plane {
        self.apply_plane_shifted(guide, 0.0)
    }

    /// Áp lưới hệ số kèm dịch exposure `delta_ev` lên toàn bộ mặt phẳng `guide`.
    #[must_use]
    pub fn apply_plane_shifted(&self, guide: &Plane, delta_ev: f32) -> Plane {
        if guide.w == 0 || guide.h == 0 {
            return Plane::new(guide.w, guide.h, 0.0);
        }
        let mut out = vec![0.0_f32; guide.data.len()];
        out.par_chunks_mut(guide.w)
            .zip(guide.data.par_chunks(guide.w))
            .enumerate()
            .for_each(|(y, (dst, src))| {
                for (x, (o, &g)) in dst.iter_mut().zip(src).enumerate() {
                    let gv = if g.is_finite() { g } else { 0.0 };
                    *o = if delta_ev == 0.0 {
                        self.eval_base(x, y, gv)
                    } else {
                        self.eval_base_shifted(x, y, gv, delta_ev)
                    };
                }
            });
        Plane {
            w: guide.w,
            h: guide.h,
            data: out,
        }
    }

    /// Dung lượng bộ nhớ (byte) của mảng hệ số `ab`.
    #[must_use]
    pub fn byte_size(&self) -> usize {
        self.ab.len() * size_of::<[f32; 2]>()
    }
}

/// Hệ số giảm mẫu `s = 2^⌈log2(max(1, r_px / 16))⌉` (plan §4.2).
#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn subsample_factor(r_px: f32) -> u32 {
    if !r_px.is_finite() || r_px <= MAX_BOX_RADIUS_SUBSAMPLED {
        return 1;
    }
    let ratio = (f64::from(r_px) / f64::from(MAX_BOX_RADIUS_SUBSAMPLED)).max(1.0);
    let exp = ratio.log2().ceil().clamp(0.0, 20.0) as u32;
    1u32 << exp
}

/// Bán kính box filter trên lưới giảm mẫu: `round(r_px / s)`, kẹp `[0, 16]`.
#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn box_radius_subsampled(r_px: f32, s: u32) -> usize {
    if !r_px.is_finite() || r_px <= 0.0 {
        return 0;
    }
    let scaled = f64::from(r_px) / f64::from(s.max(1));
    scaled
        .round()
        .clamp(0.0, f64::from(MAX_BOX_RADIUS_SUBSAMPLED)) as usize
}

#[inline]
fn sanitize_f64(v: f32) -> f64 {
    if v.is_finite() { f64::from(v) } else { 0.0 }
}

/// Giảm mẫu trung bình hộp `s × s` (tổng `f64` theo thứ tự hàng-cột cố định).
#[allow(clippy::cast_precision_loss)]
fn downsample_box_f64(src: &Plane, s: usize) -> (usize, usize, Vec<f64>) {
    if src.w == 0 || src.h == 0 {
        return (0, 0, Vec::new());
    }
    if s <= 1 {
        return (
            src.w,
            src.h,
            src.data.iter().map(|&v| sanitize_f64(v)).collect(),
        );
    }
    let w_s = src.w.div_ceil(s);
    let h_s = src.h.div_ceil(s);
    let mut out = vec![0.0_f64; w_s * h_s];
    out.par_chunks_mut(w_s).enumerate().for_each(|(gy, row)| {
        let y0 = gy * s;
        let y1 = (y0 + s).min(src.h);
        for (gx, cell) in row.iter_mut().enumerate() {
            let x0 = gx * s;
            let x1 = (x0 + s).min(src.w);
            let mut sum = 0.0_f64;
            for y in y0..y1 {
                let off = y * src.w;
                for x in x0..x1 {
                    sum += sanitize_f64(src.data[off + x]);
                }
            }
            *cell = sum / ((y1 - y0) * (x1 - x0)) as f64;
        }
    });
    (w_s, h_s, out)
}

/// Box filter 1D tổng chạy `f64` với kẹp biên (plan §12).
#[allow(clippy::cast_precision_loss)]
fn box_1d_f64(src: &[f64], dst: &mut [f64], r: usize) {
    let n = src.len();
    if n == 0 {
        return;
    }
    if r == 0 {
        dst.copy_from_slice(src);
        return;
    }
    let win = (2 * r + 1) as f64;
    let mut sum = (r as f64) * src[0];
    for k in 0..=r {
        sum += src[k.min(n - 1)];
    }
    for (i, out) in dst.iter_mut().enumerate() {
        *out = sum / win;
        let leave = src[i.saturating_sub(r)];
        let enter = src[(i + r + 1).min(n - 1)];
        sum += enter - leave;
    }
}

fn transpose_f64(src: &[f64], w: usize, h: usize) -> Vec<f64> {
    let mut dst = vec![0.0_f64; w * h];
    for y in 0..h {
        let row = &src[y * w..(y + 1) * w];
        for (x, &v) in row.iter().enumerate() {
            dst[x * h + y] = v;
        }
    }
    dst
}

/// Box filter 2D tách được trên lát `f64` (`w × h`), kẹp biên.
fn box_2d_f64(src: &[f64], w: usize, h: usize, r: usize) -> Vec<f64> {
    if w == 0 || h == 0 || r == 0 {
        return src.to_vec();
    }
    let mut tmp = vec![0.0_f64; w * h];
    tmp.par_chunks_mut(w)
        .zip(src.par_chunks(w))
        .for_each(|(dst, row)| box_1d_f64(row, dst, r));

    let trans = transpose_f64(&tmp, w, h);
    let mut trans_out = vec![0.0_f64; w * h];
    trans_out
        .par_chunks_mut(h)
        .zip(trans.par_chunks(h))
        .for_each(|(dst, col)| box_1d_f64(col, dst, r));

    transpose_f64(&trans_out, h, w)
}

/// Box filter tách được 2D bán kính `r` (kẹp biên, tổng chạy f64 theo hàng — plan §12).
#[must_use]
#[allow(clippy::cast_possible_truncation)]
pub fn box_filter_plane(src: &Plane, r: usize) -> Plane {
    if src.w == 0 || src.h == 0 {
        return Plane::new(src.w, src.h, 0.0);
    }
    let data_f64: Vec<f64> = src.data.iter().map(|&v| sanitize_f64(v)).collect();
    let filtered = box_2d_f64(&data_f64, src.w, src.h, r);
    Plane {
        w: src.w,
        h: src.h,
        data: filtered.into_iter().map(|v| v as f32).collect(),
    }
}

/// Tính `(s, w_s, h_s, r_s, a, b)` ở độ chính xác `f64`.
fn compute_raw_ab_f64(
    guide: &Plane,
    src: &Plane,
    r_px: f32,
    eps: f32,
) -> (u32, usize, usize, usize, Vec<f64>, Vec<f64>) {
    if guide.w == 0 || guide.h == 0 || guide.w != src.w || guide.h != src.h {
        return (1, 0, 0, 0, Vec::new(), Vec::new());
    }
    let s = subsample_factor(r_px);
    let r_s = box_radius_subsampled(r_px, s);
    let eps_f64 = if eps.is_finite() {
        f64::from(eps).max(EPS_FLOOR)
    } else {
        EPS_FLOOR
    };

    let (w_s, h_s, guide_s) = downsample_box_f64(guide, s as usize);
    let guide_sq: Vec<f64> = guide_s.iter().map(|&v| v * v).collect();
    let mean_guide = box_2d_f64(&guide_s, w_s, h_s, r_s);
    let mean_guide_sq = box_2d_f64(&guide_sq, w_s, h_s, r_s);

    let n = w_s * h_s;
    let mut a_vec = Vec::with_capacity(n);
    let mut b_vec = Vec::with_capacity(n);

    if std::ptr::eq(guide, src) {
        // Tự dẫn: cov(I, I) = var(I) ⇒ b = (1 − a)·μ (plan §4.2).
        for k in 0..n {
            let mu = mean_guide[k];
            let var = (mean_guide_sq[k] - mu * mu).max(0.0);
            let a = var / (var + eps_f64);
            let b = (1.0 - a) * mu;
            a_vec.push(a);
            b_vec.push(b);
        }
    } else {
        let (_, _, src_s) = downsample_box_f64(src, s as usize);
        let prod_s: Vec<f64> = guide_s.iter().zip(&src_s).map(|(&i, &p)| i * p).collect();
        let mean_src = box_2d_f64(&src_s, w_s, h_s, r_s);
        let mean_prod = box_2d_f64(&prod_s, w_s, h_s, r_s);
        for k in 0..n {
            let mu_g = mean_guide[k];
            let mu_p = mean_src[k];
            let var = (mean_guide_sq[k] - mu_g * mu_g).max(0.0);
            let cov = mean_prod[k] - mu_g * mu_p;
            let a = cov / (var + eps_f64);
            let b = mu_p - a * mu_g;
            a_vec.push(a);
            b_vec.push(b);
        }
    }
    (s, w_s, h_s, r_s, a_vec, b_vec)
}

/// Tính hệ số thô `(a, b)` trước bước làm mượt `box_r_s` trên lưới giảm mẫu `s`.
#[must_use]
#[allow(clippy::cast_possible_truncation)]
pub fn guided_raw_ab(guide: &Plane, src: &Plane, r_px: f32, eps: f32) -> GuidedCoefGrid {
    let (s, w_s, h_s, _, a_vec, b_vec) = compute_raw_ab_f64(guide, src, r_px, eps);
    let ab = a_vec
        .into_iter()
        .zip(b_vec)
        .map(|(a, b)| [a as f32, b as f32])
        .collect();
    GuidedCoefGrid {
        s,
        w: w_s as u32,
        h: h_s as u32,
        ab,
    }
}

/// Fast guided filter dẫn chéo (`guide` dẫn cho `src`), trả lưới `(ā, b̄)`.
#[must_use]
#[allow(clippy::cast_possible_truncation)]
pub fn guided_coefs_cross(guide: &Plane, src: &Plane, r_px: f32, eps: f32) -> GuidedCoefGrid {
    let (s, w_s, h_s, r_s, a_vec, b_vec) = compute_raw_ab_f64(guide, src, r_px, eps);
    if w_s == 0 || h_s == 0 {
        return GuidedCoefGrid {
            s,
            w: 0,
            h: 0,
            ab: Vec::new(),
        };
    }
    let mean_a = box_2d_f64(&a_vec, w_s, h_s, r_s);
    let mean_b = box_2d_f64(&b_vec, w_s, h_s, r_s);
    let ab = mean_a
        .into_iter()
        .zip(mean_b)
        .map(|(a, b)| [a as f32, b as f32])
        .collect();
    GuidedCoefGrid {
        s,
        w: w_s as u32,
        h: h_s as u32,
        ab,
    }
}

/// Fast guided filter tự dẫn (`guide = src = ℓ`), trả lưới `(ā, b̄)` (plan §4.2).
#[must_use]
pub fn guided_coefs(l: &Plane, r_px: f32, eps: f32) -> GuidedCoefGrid {
    guided_coefs_cross(l, l, r_px, eps)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn box_filter_constant_and_empty() {
        let empty = Plane::new(0, 0, 0.0);
        assert_eq!(box_filter_plane(&empty, 4).data.len(), 0);
        assert_eq!(guided_coefs(&empty, 8.0, 0.25).ab.len(), 0);

        let one = Plane::new(1, 1, 3.5);
        assert!((box_filter_plane(&one, 8).at(0, 0) - 3.5).abs() < 1e-6);

        let flat = Plane::new(33, 27, -2.75);
        let out = box_filter_plane(&flat, 5);
        assert!(out.data.iter().all(|&v| (v - (-2.75)).abs() < 1e-6));
    }

    #[test]
    fn small_detail_0_2_ev_is_smoothed() {
        // Plan §4.2: chi tiết ±0,2 EV (phương sai 0,04) với ε = 0,25 ⇒ a ≈ 0,14
        let p = Plane::from_fn(64, 64, |x, _| if x % 2 == 0 { -0.2 } else { 0.2 });
        let raw = guided_raw_ab(&p, &p, 8.0, 0.25);
        let a_mid = raw.at(32, 32)[0];
        assert!(
            (a_mid - 0.138).abs() < 0.02,
            "chi tiết 0,2 EV phải có a ≈ 0,14, thực tế {a_mid}"
        );
    }
}
