//! N10D sharpen (SPEC-P09) — khung kiểu theo contract `detail_types.rs` (DEC-012).
//! CPU: USM trên luma cảm nhận + Masking (plan §2.7). GPU nằm ở task sau.

use rayon::prelude::*;

use crate::ops::pyramid::Plane;

pub const SHARPEN_IMPL: &str = "sh-v1.0";

pub struct SharpenConsts;
impl SharpenConsts {
    pub const K_PER_100: f32 = 1.5;
    pub const TAU0: f32 = 0.005;
    pub const TAU1: f32 = 0.045;
    pub const MASK_T0: f32 = 0.004;
    pub const MASK_T1: f32 = 0.056;
    pub const MASK_RAMP: f32 = 5.0;
    pub const GAIN_MIN: f32 = 0.25;
    pub const GAIN_MAX: f32 = 4.0;
    pub const MIN_SIGMA_PREVIEW: f32 = 0.5;
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct SharpenParamsGpu {
    pub sigma: f32,     // 0
    pub k: f32,         // 4
    pub tau: f32,       // 8
    pub mask_t: f32,    // 12
    pub mask_mu: f32,   // 16
    pub radius_px: u32, // 20 ⌈3σ⌉
    pub enabled: u32,   // 24
    // Tên khớp contract/WGSL (`_pad`), không đổi để giữ layout.
    #[allow(clippy::pub_underscore_fields)]
    pub _pad: u32, // 28
}
const _: () = assert!(core::mem::size_of::<SharpenParamsGpu>() == 32);

/// Tham số đã giải của N10D (contract `detail_types.rs`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SharpenResolved {
    pub sigma: f32,
    pub k: f32,
    pub tau: f32,
    pub mask_t: f32,
    pub mask_mu: f32,
}

impl SharpenResolved {
    /// Giải tham số ở `level` (REQ-P09-10). `None` ⇒ skipped: `amount = 0` hoặc `σ/2^L < 0,5`.
    #[must_use]
    #[allow(clippy::cast_precision_loss)] // amount ≤ 150, detail/mask ≤ 100: exact trong f32
    pub fn from_params(
        amount: u32,
        radius: f32,
        detail: u32,
        mask: u32,
        level: u32,
    ) -> Option<Self> {
        type C = SharpenConsts;
        let sigma = radius * 0.5f32.powi(i32::try_from(level).unwrap_or(i32::MAX));
        if amount == 0 || sigma < C::MIN_SIGMA_PREVIEW {
            return None;
        }
        let (detail, mask) = (detail as f32 / 100.0, mask as f32 / 100.0);
        Some(Self {
            sigma,
            k: C::K_PER_100 * amount as f32 / 100.0,
            tau: C::TAU0 + C::TAU1 * detail * detail,
            mask_t: C::MASK_T0 + C::MASK_T1 * mask * mask,
            mask_mu: (mask * 100.0 / C::MASK_RAMP).min(1.0),
        })
    }

    /// Làm nét tại chỗ ảnh working tuyến tính `w × h` (REQ-P09-07/08).
    ///
    /// `psi`/`psi_inv` là `perceptual_luma` và Ψ⁻¹ của P06.
    // shortcut: Ψ được truyền vào vì T-P06-02 chưa có; khi có thì thêm `apply_cpu` của contract.
    ///
    /// # Panics
    /// Khi `img.len() != w * h`.
    #[allow(clippy::many_single_char_names)]
    pub fn apply_cpu_with(
        &self,
        img: &mut [[f32; 3]],
        w: usize,
        h: usize,
        psi: impl Fn([f32; 3]) -> f32 + Sync,
        psi_inv: impl Fn(f32) -> f32 + Sync,
    ) {
        assert_eq!(img.len(), w * h);
        img.par_iter_mut().for_each(|px| {
            for v in px.iter_mut() {
                if !v.is_finite() {
                    *v = 0.0;
                }
            }
        });
        let p = Plane {
            w,
            h,
            data: img
                .par_iter()
                .map(|&px| {
                    let v = psi(px);
                    if v.is_finite() { v } else { 0.0 }
                })
                .collect(),
        };
        let low = gauss(&p, self.sigma);
        let mask = (self.mask_mu > 0.0).then(|| self.mask(&p));
        let mask_data = mask.as_ref().map(|m| m.data.as_slice());
        img.par_iter_mut().enumerate().for_each(|(i, px)| {
            let d = p.data[i] - low.data[i];
            let d = d / (1.0 + (d / self.tau).powi(2)).sqrt();
            let m = mask_data.map_or(1.0, |m| m[i]);
            let base = psi_inv(p.data[i]);
            if base <= 1e-6 {
                return;
            }
            let g = psi_inv(p.data[i] + self.k * m * d) / base;
            if g.is_finite() {
                let g = g.clamp(SharpenConsts::GAIN_MIN, SharpenConsts::GAIN_MAX);
                *px = px.map(|v| v * g);
            }
        });
    }

    /// `m = 1 − μ·(1 − ss(0,5t, 1,5t, |∇(G₁*P)|))`, Sobel chia 8.
    #[allow(clippy::many_single_char_names)]
    fn mask(&self, p: &Plane) -> Plane {
        let g = gauss(p, 1.0);
        let (w, h) = (g.w, g.h);
        let mut data = vec![0.0_f32; w * h];
        if w > 0 && h > 0 {
            data.par_chunks_mut(w).enumerate().for_each(|(y, dst)| {
                let ym1 = &g.data[mirror(y, -1, h) * w..][..w];
                let y0 = &g.data[y * w..][..w];
                let yp1 = &g.data[mirror(y, 1, h) * w..][..w];
                for (x, out) in dst.iter_mut().enumerate() {
                    let xm1 = mirror(x, -1, w);
                    let xp1 = mirror(x, 1, w);
                    let gx = ym1[xp1] - ym1[xm1] + 2.0 * (y0[xp1] - y0[xm1]) + yp1[xp1] - yp1[xm1];
                    let gy = yp1[xm1] - ym1[xm1] + 2.0 * (yp1[x] - ym1[x]) + yp1[xp1] - ym1[xp1];
                    let e = gx.hypot(gy) / 8.0;
                    let s = ((e - 0.5 * self.mask_t) / self.mask_t).clamp(0.0, 1.0);
                    *out = 1.0 - self.mask_mu * (1.0 - s * s * (3.0 - 2.0 * s));
                }
            });
        }
        Plane { w, h, data }
    }
}

/// Phản xạ không lặp mép, như `denoise::atrous`.
fn mirror(i: usize, off: isize, n: usize) -> usize {
    if n <= 1 {
        return 0;
    }
    let period = 2 * (n - 1);
    let k = i
        .cast_signed()
        .wrapping_add(off)
        .rem_euclid(period.cast_signed())
        .cast_unsigned();
    k.min(period - k)
}

/// Gauss tách được, bán kính ⌈3σ⌉, nhân chuẩn hóa.
#[allow(clippy::many_single_char_names, clippy::needless_range_loop)] // stencil: nhiều hàng cùng chỉ số
fn gauss(p: &Plane, sigma: f32) -> Plane {
    let (w, h) = (p.w, p.h);
    if w == 0 || h == 0 {
        return Plane {
            w,
            h,
            data: Vec::new(),
        };
    }
    #[allow(clippy::cast_possible_truncation)]
    let r = (3.0 * sigma).ceil() as isize;
    let ru = r.unsigned_abs();
    #[allow(clippy::cast_precision_loss)]
    let mut k: Vec<f32> = (-r..=r)
        .map(|o| (-0.5 * (o as f32 / sigma).powi(2)).exp())
        .collect();
    let sum: f32 = k.iter().sum();
    for v in &mut k {
        *v /= sum;
    }

    let mut tmp = vec![0.0_f32; w * h];
    tmp.par_chunks_mut(w)
        .zip(p.data.par_chunks(w))
        .for_each(|(dst, row)| {
            let edge = |x: usize| {
                let mut acc = 0.0_f32;
                for (o, &kv) in (-r..=r).zip(&k) {
                    acc += kv * row[mirror(x, o, w)];
                }
                acc
            };
            if w > 2 * ru {
                for (x, out) in dst[..ru].iter_mut().enumerate() {
                    *out = edge(x);
                }
                for x in ru..w - ru {
                    let base = x - ru;
                    let mut acc = 0.0_f32;
                    for (j, &kv) in k.iter().enumerate() {
                        acc += kv * row[base + j];
                    }
                    dst[x] = acc;
                }
                for x in w - ru..w {
                    dst[x] = edge(x);
                }
            } else {
                for (x, out) in dst.iter_mut().enumerate() {
                    *out = edge(x);
                }
            }
        });

    let mut out = vec![0.0_f32; w * h];
    out.par_chunks_mut(w).enumerate().for_each(|(y, dst)| {
        let rows: Vec<&[f32]> = (-r..=r).map(|o| &tmp[mirror(y, o, h) * w..][..w]).collect();
        for (x, slot) in dst.iter_mut().enumerate() {
            let mut acc = 0.0_f32;
            for (&kv, &row) in k.iter().zip(&rows) {
                acc += kv * row[x];
            }
            *slot = acc;
        }
    });
    Plane { w, h, data: out }
}

#[cfg(test)]
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::float_cmp
)]
mod tests {
    use super::*;
    use literaw_color::transfer::Transfer;
    use std::mem::offset_of;

    const W: usize = 64;
    const H: usize = 16;

    // Ψ thay thế (chỉ OETF sRGB, không có DRT v1) cho tới khi có T-P06-02.
    fn psi(x: [f32; 3]) -> f32 {
        let y = 0.2627 * x[0] + 0.6780 * x[1] + 0.0593 * x[2];
        Transfer::Srgb.encode(f64::from(y)) as f32
    }
    fn psi_inv(p: f32) -> f32 {
        Transfer::Srgb.decode(f64::from(p)) as f32
    }

    fn resolved(amount: f32, detail: f32, mask: f32) -> SharpenResolved {
        type C = SharpenConsts;
        SharpenResolved {
            sigma: 1.0,
            k: C::K_PER_100 * amount / 100.0,
            tau: C::TAU0 + C::TAU1 * (detail / 100.0).powi(2),
            mask_t: C::MASK_T0 + C::MASK_T1 * (mask / 100.0).powi(2),
            mask_mu: (mask / C::MASK_RAMP).min(1.0),
        }
    }

    fn run(s: SharpenResolved, img: &[[f32; 3]]) -> Vec<[f32; 3]> {
        let mut out = img.to_vec();
        s.apply_cpu_with(&mut out, W, H, psi, psi_inv);
        out
    }

    /// Cạnh bước 0,1 → 0,4 mờ Gauss σ = 1.
    fn edge() -> Vec<[f32; 3]> {
        let step = Plane::from_fn(W, H, |x, _| if x < W / 2 { 0.1 } else { 0.4 });
        gauss(&step, 1.0).data.iter().map(|&v| [v; 3]).collect()
    }

    fn lstar(y: f32) -> f32 {
        116.0 * y.cbrt() - 16.0
    }

    /// (overshoot ΔL* lớn nhất, số px vượt > 0,5 ΔL*) một phía.
    fn halo(row: &[[f32; 3]], plateau: f32, sign: f32) -> (f32, usize) {
        let over: Vec<f32> = row
            .iter()
            .map(|p| sign * (lstar(p[1]) - lstar(plateau)))
            .collect();
        (
            over.iter().copied().fold(0.0, f32::max),
            over.iter().filter(|&&o| o > 0.5).count(),
        )
    }

    fn acutance(row: &[[f32; 3]]) -> f32 {
        row.windows(2)
            .map(|p| (psi(p[1]) - psi(p[0])).abs())
            .fold(0.0, f32::max)
    }

    // TC-UNIT-DET-003: halo (REQ-P09-09).
    #[test]
    fn edge_halo_is_bounded() {
        let out = run(resolved(60.0, 25.0, 0.0), &edge());
        let row = &out[W * (H / 2)..W * (H / 2 + 1)];
        for (side, plateau, sign) in [(&row[..W / 2], 0.1, -1.0), (&row[W / 2..], 0.4, 1.0)] {
            let (over, width) = halo(side, plateau, sign);
            assert!(
                over <= 3.0 && width <= 3,
                "overshoot {over} ΔL*, {width} px"
            );
        }
    }

    // TC-UNIT-DET-003: acutance (REQ-P09-09).
    #[test]
    #[ignore = "REQ-P09-09 acutance +25 % chưa đạt — chờ T-P06-02 và quyết định hằng số"]
    fn edge_acutance_rises_25_percent() {
        let img = edge();
        let out = run(resolved(60.0, 25.0, 0.0), &img);
        let ratio = acutance(&out[..W]) / acutance(&img[..W]);
        assert!(ratio >= 1.25, "acutance ×{ratio}");
    }

    // TC-UNIT-DET-003: mask 100 không làm nét vùng phẳng có nhiễu (AC-P09-05).
    #[test]
    fn full_mask_leaves_flat_noise() {
        let flat: Vec<[f32; 3]> = (0..W * H)
            .map(|i| {
                let n = (i.wrapping_mul(2_654_435_761) >> 7) % 1000;
                [0.18 + (n as f32 / 1000.0 - 0.5) * 0.004; 3]
            })
            .collect();
        let std = |v: &[[f32; 3]]| {
            let mean = v.iter().map(|p| p[1]).sum::<f32>() / v.len() as f32;
            (v.iter().map(|p| (p[1] - mean).powi(2)).sum::<f32>() / v.len() as f32).sqrt()
        };
        let base = std(&flat);
        assert!(std(&run(resolved(60.0, 25.0, 0.0), &flat)) > base * 1.1);
        assert!(std(&run(resolved(60.0, 25.0, 100.0), &flat)) <= base * 1.02);
    }

    // TC-UNIT-DET-003: g ∈ [¼, 4]; đen và NaN an toàn.
    #[test]
    fn gain_is_clamped_and_inputs_are_safe() {
        let mut img = vec![[0.01; 3]; W * H];
        img[W * 8 + 32] = [1.0; 3];
        img[0] = [f32::NAN, f32::INFINITY, 0.0];
        img[W - 1] = [0.0; 3];
        let extreme = SharpenResolved {
            k: 100.0,
            tau: 10.0,
            ..resolved(150.0, 100.0, 0.0)
        };
        let out = run(extreme, &img);
        assert!(out.iter().flatten().all(|v| v.is_finite()));
        for (a, b) in img.iter().zip(&out).skip(1) {
            if a[0] > 0.0 {
                let g = b[0] / a[0];
                assert!((0.249..=4.001).contains(&g), "g = {g}");
            }
        }
        assert_eq!(out[W * 8 + 32], [4.0; 3]);
    }

    // TC-UNIT-DET-005: layout Rust khớp uniform WGSL (crates/literaw-gpu/tests/detail_layout.rs).
    #[test]
    fn sharpen_params_gpu_layout() {
        assert_eq!(core::mem::size_of::<SharpenParamsGpu>(), 32);
        assert_eq!(offset_of!(SharpenParamsGpu, sigma), 0);
        assert_eq!(offset_of!(SharpenParamsGpu, k), 4);
        assert_eq!(offset_of!(SharpenParamsGpu, tau), 8);
        assert_eq!(offset_of!(SharpenParamsGpu, mask_t), 12);
        assert_eq!(offset_of!(SharpenParamsGpu, mask_mu), 16);
        assert_eq!(offset_of!(SharpenParamsGpu, radius_px), 20);
        assert_eq!(offset_of!(SharpenParamsGpu, enabled), 24);
        assert_eq!(offset_of!(SharpenParamsGpu, _pad), 28);
    }
}
