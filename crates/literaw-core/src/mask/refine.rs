//! SPEC-M01 T-M01-03 — chuỗi sau kết hợp (REQ-M01-11):
//! contrast → smooth → feather → invert → opacity.

use std::collections::BTreeMap;
use std::ops::Range;

use rayon::prelude::*;

use super::feather::{FeatherPlan, blur, resample};
use crate::ops::pyramid::Plane;
use crate::params::mask::Mask;

/// `clamp(0,5 + (α − 0,5)·(1 + 3c), 0, 1)`, c ∈ [0,1].
#[must_use]
pub fn contrast(a: f32, c: f32) -> f32 {
    (0.5 + (a - 0.5) * (1.0 + 3.0 * c)).clamp(0.0, 1.0)
}

/// Làm mượt giữ biên — mặc định 1.0 joint bilateral, không guided filter (DEC-067/RISK-018, spec Q6).
pub trait EdgeAwareSmoother {
    fn smooth(&self, alpha: &mut [f32], guide: &[[f32; 3]], w: u32, h: u32, strength: f32);
}

/// Joint bilateral (Petschnigg 2004, Eisemann & Durand 2004) trên guide trung tính Oklab.
#[derive(Debug, Clone, Copy)]
pub struct JointBilateral {
    /// Số px của 1 ℓ ở level đang chạy.
    px_per_l: f32,
}

impl JointBilateral {
    /// σ không gian (ℓ) khi `strength = 1`: 6 px L0 ở 24MP. Spec không ấn định, chờ Imaging duyệt.
    pub const SIGMA_S: f32 = 0.001;
    /// σ màu Oklab, cùng giá trị σ_c của Auto Mask (REQ-M01-09).
    pub const SIGMA_R: f32 = 0.04;

    /// `o_long` = `max(W_O, H_O)` ở L0; `level` = [`FeatherPlan::level`].
    #[must_use]
    #[allow(clippy::cast_precision_loss)] // cạnh ảnh < 2^24
    pub fn at_level(o_long: u32, level: u8) -> Self {
        Self {
            px_per_l: o_long as f32 / 2f32.powi(level.into()),
        }
    }

    fn sigma_px(self, strength: f32) -> f32 {
        Self::SIGMA_S * strength * self.px_per_l
    }

    /// Bán kính nhân `⌈2σ_s⌉` px, cũng là halo cần cho tile.
    #[must_use]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // σ hữu hạn, ≥ 0
    pub fn halo(&self, strength: f32) -> u32 {
        (2.0 * self.sigma_px(strength)).ceil() as u32
    }
}

impl EdgeAwareSmoother for JointBilateral {
    /// # Panics
    /// Khi `alpha` hoặc `guide` khác `w·h`.
    #[allow(clippy::cast_precision_loss, clippy::many_single_char_names)] // bán kính nhỏ
    fn smooth(&self, alpha: &mut [f32], guide: &[[f32; 3]], w: u32, h: u32, strength: f32) {
        let (w, h) = (w as usize, h as usize);
        assert_eq!(alpha.len(), w * h);
        assert_eq!(guide.len(), w * h);
        let sigma = self.sigma_px(strength);
        if sigma < 0.1 {
            return; // trọng số pixel kề < e⁻⁵⁰; σ² nhỏ hơn nữa tràn về 0 ⇒ NaN
        }
        let r = self.halo(strength) as usize;
        let ks = -0.5 / sigma.powi(2);
        let kr = -0.5 / Self::SIGMA_R.powi(2);
        let src = alpha.to_vec();
        for (i, out) in alpha.iter_mut().enumerate() {
            let (x, y) = (i % w, i / w);
            let g = guide[i];
            let (mut sum, mut norm) = (0.0f32, 0.0f32);
            for v in y.saturating_sub(r)..=(y + r).min(h - 1) {
                for u in x.saturating_sub(r)..=(x + r).min(w - 1) {
                    let q = guide[v * w + u];
                    let ds = (u.abs_diff(x).pow(2) + v.abs_diff(y).pow(2)) as f32;
                    let dr: f32 = (0..3).map(|c| (q[c] - g[c]).powi(2)).sum();
                    let k = (ks * ds + kr * dr).exp();
                    sum += k * src[v * w + u];
                    norm += k;
                }
            }
            *out = (sum / norm).clamp(0.0, 1.0); // norm ≥ 1: có pixel tâm
        }
    }
}

/// [`JointBilateral`] chạy song song qua [`joint_bilateral_multi`].
pub(crate) struct ParallelBilateral(pub JointBilateral);

impl EdgeAwareSmoother for ParallelBilateral {
    fn smooth(&self, alpha: &mut [f32], guide: &[[f32; 3]], w: u32, h: u32, strength: f32) {
        joint_bilateral_multi(&mut [alpha], guide, w, h, self.0.sigma_px(strength));
    }
}

/// Số hàng ra của một dải song song.
const BAND: usize = 32;
/// Số cột tính một lượt (hàng tích lũy của mọi plane nằm trong L1), cũng là đơn vị xét `flat`.
const BLOCK: usize = 64;
/// Tỉ lệ lưới thô của [`joint_bilateral_quarter`].
const GRID: usize = 4;
/// 1/4 bước R8: cửa sổ dao động ≤ `±FLAT` thì bỏ qua lọc, lệch tối đa 1/2 bước R8.
const FLAT: f32 = 0.25 / 255.0;

/// Nhân của một lượt lọc.
#[derive(Clone, Copy)]
struct Kernel {
    sigma: f32,
    r: usize,
    /// Khối mà mọi plane lệch ≤ `flat` so với α đầu khối trong cả cửa sổ thì giữ nguyên α nguồn
    /// (kết quả là trung bình lồi nên lệch ≤ `2·flat`). `None` = luôn lọc.
    flat: Option<f32>,
}

impl Kernel {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // σ hữu hạn, > 0
    fn new(sigma: f32, flat: Option<f32>) -> Self {
        let r = (2.0 * sigma).ceil() as usize;
        Self { sigma, r, flat }
    }
}

/// Joint bilateral nhiều plane trên một guide, dùng chung trọng số `k` (SPEC-M04 plan §2.6).
/// Cùng công thức, bán kính `⌈2σ_s⌉` và `SIGMA_R` với [`JointBilateral`]; `sigma_s_px` theo px lưới
/// đang chạy.
///
/// # Panics
/// Khi một plane hoặc `guide_oklab` khác `w·h`.
pub fn joint_bilateral_multi(
    planes: &mut [&mut [f32]],
    guide_oklab: &[[f32; 3]],
    w: u32,
    h: u32,
    sigma_s_px: f32,
) {
    let w = w as usize;
    assert_eq!(guide_oklab.len(), w * h as usize);
    if sigma_s_px < 0.1 {
        return; // như `JointBilateral::smooth`
    }
    let src: Vec<Vec<f32>> = planes.iter().map(|p| p.to_vec()).collect();
    let out = planes.iter_mut().map(|p| &mut **p).collect();
    filter_bands(
        out,
        guide_oklab,
        w,
        Kernel::new(sigma_s_px, None),
        |c, rows| src[c][rows.start * w..rows.end * w].to_vec(),
    );
}

/// Tinh biên các plane `(α, r)` ở độ phân giải mask, `r = 2σ_s` px mask: joint bilateral trên lưới
/// 1/4 (bán kính `r/4`), rồi nâng về bằng song tuyến + joint bilateral với `σ_s` = 1 px lưới và
/// guide ở độ phân giải mask (SPEC-M04 plan §2.6).
///
/// # Panics
/// Khi một plane hoặc `guide_oklab` khác `w·h`.
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // cạnh lưới < w, h; GRID = 4
pub fn joint_bilateral_quarter(
    planes: &mut [(&mut [f32], f32)],
    guide_oklab: &[[f32; 3]],
    w: u32,
    h: u32,
) {
    let (w, h) = (w as usize, h as usize);
    assert_eq!(guide_oklab.len(), w * h);
    let (gw, gh) = (w.div_ceil(GRID), h.div_ceil(GRID));
    let guide = box_down(guide_oklab, w, h);
    let mut grid: Vec<(Vec<f32>, f32)> = planes
        .iter()
        .map(|(p, r)| {
            assert_eq!(p.len(), w * h);
            let p = box_down(p.as_chunks::<1>().0, w, h);
            (p.into_flattened(), *r)
        })
        .collect();
    grid.iter_mut()
        .fold(BTreeMap::<u32, Vec<&mut [f32]>>::new(), |mut m, (p, r)| {
            m.entry(r.to_bits()).or_default().push(p);
            m
        })
        .into_iter()
        .for_each(|(r, mut same_r)| {
            let sigma = f32::from_bits(r) / (2 * GRID) as f32;
            joint_bilateral_multi(&mut same_r, &guide, gw as u32, gh as u32, sigma);
        });
    let out = planes.iter_mut().map(|(p, _)| &mut **p).collect();
    let xs: Vec<_> = (0..w).map(|x| bilinear(x, gw)).collect();
    filter_bands(
        out,
        guide_oklab,
        w,
        Kernel::new(GRID as f32, Some(FLAT)),
        |c, rows| {
            let g = &grid[c].0;
            rows.flat_map(|y| {
                let (y0, y1, ty) = bilinear(y, gh);
                xs.iter().map(move |&(x0, x1, tx)| {
                    let row = |j: usize| g[j * gw + x0] + tx * (g[j * gw + x1] - g[j * gw + x0]);
                    row(y0) + ty * (row(y1) - row(y0))
                })
            })
            .collect()
        },
    );
}

/// Hai mẫu lưới kề và trọng số mẫu sau của tâm pixel `i`, biên kẹp.
#[allow(clippy::cast_precision_loss)] // cạnh ảnh < 2^24
fn bilinear(i: usize, n: usize) -> (usize, usize, f32) {
    let u = ((i as f32 + 0.5) / GRID as f32 - 0.5).max(0.0);
    let i0 = (i.saturating_sub(GRID / 2) / GRID).min(n - 1);
    (i0, (i0 + 1).min(n - 1), u - i0 as f32)
}

/// Trung bình khối `GRID × GRID`, biên kẹp (REQ-P11-01).
#[allow(clippy::cast_precision_loss)] // GRID² = 16
fn box_down<const N: usize>(src: &[[f32; N]], w: usize, h: usize) -> Vec<[f32; N]> {
    let gw = w.div_ceil(GRID);
    let mut out = vec![[0.0; N]; gw * h.div_ceil(GRID)];
    out.par_chunks_mut(gw.max(1))
        .enumerate()
        .for_each(|(gy, row)| {
            for y in (gy * GRID..(gy + 1) * GRID).map(|y| y.min(h - 1)) {
                for (gx, out) in row.iter_mut().enumerate() {
                    for x in (gx * GRID..(gx + 1) * GRID).map(|x| x.min(w - 1)) {
                        for (o, v) in out.iter_mut().zip(src[y * w + x]) {
                            *o += v / (GRID * GRID) as f32;
                        }
                    }
                }
            }
        });
    out
}

/// Lọc song song theo dải hàng vào `planes`; `src(plane, hàng)` cấp α nguồn của dải kèm halo.
fn filter_bands(
    planes: Vec<&mut [f32]>,
    guide: &[[f32; 3]],
    w: usize,
    kernel: Kernel,
    src: impl Fn(usize, Range<usize>) -> Vec<f32> + Sync,
) {
    if guide.is_empty() {
        return;
    }
    let (h, r) = (guide.len() / w, kernel.r);
    let mut bands: Vec<Vec<&mut [f32]>> = Vec::new();
    bands.resize_with(h.div_ceil(BAND), Vec::new);
    for p in planes {
        assert_eq!(p.len(), w * h);
        for (band, rows) in bands.iter_mut().zip(p.chunks_mut(BAND * w)) {
            band.push(rows);
        }
    }
    bands.par_iter_mut().enumerate().for_each(|(i, out)| {
        let y0 = i * BAND;
        let rows = y0.saturating_sub(r)..(y0 + BAND + r).min(h);
        let band = &guide[rows.start * w..rows.end * w];
        let guide = [0, 1, 2].map(|c| band.iter().map(|g| g[c]).collect::<Vec<_>>());
        let src: Vec<_> = (0..out.len()).map(|c| src(c, rows.clone())).collect();
        filter_rows(out, &guide, &src, w, kernel, y0 - rows.start);
    });
}

/// Lọc một dải: hàng ra đầu tiên là hàng `first` của `guide`/`src`. Cộng dồn theo từng độ lệch
/// của nhân trên cả khối cột (vector hóa được), cùng thứ tự cộng với `JointBilateral::smooth`.
#[allow(clippy::cast_precision_loss, clippy::many_single_char_names)] // bán kính nhỏ
fn filter_rows(
    out: &mut [&mut [f32]],
    guide: &[Vec<f32>; 3],
    src: &[Vec<f32>],
    w: usize,
    kernel: Kernel,
    first: usize,
) {
    let rows = guide[0].len() / w;
    let Kernel { sigma, r, flat } = kernel;
    let ks = -0.5 / sigma.powi(2);
    let (mut k, mut norm) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
    let n_rows = out.first().map_or(0, |p| p.len() / w);
    for (i, b0) in (0..n_rows).flat_map(|i| (0..w).step_by(BLOCK).map(move |b0| (i, b0))) {
        let (y, b1) = (first + i, (b0 + BLOCK).min(w));
        if flat.is_some_and(|tol| {
            let (u0, u1) = (b0.saturating_sub(r), (b1 + r).min(w));
            src.iter().all(|s| {
                let a = s[y * w + b0];
                (y.saturating_sub(r)..=(y + r).min(rows - 1)).all(|v| {
                    let row = &s[v * w + u0..v * w + u1];
                    row.iter().all(|s| (s - a).abs() <= tol)
                })
            })
        }) {
            for (o, s) in out.iter_mut().zip(src) {
                o[i * w + b0..i * w + b1].copy_from_slice(&s[y * w + b0..y * w + b1]);
            }
            continue;
        }
        norm.fill(0.0);
        for p in out.iter_mut() {
            p[i * w + b0..i * w + b1].fill(0.0);
        }
        for v in y.saturating_sub(r)..=(y + r).min(rows - 1) {
            for du in 0..=2 * r {
                // u = x + du − r nằm trong [0, w)
                let x0 = r.saturating_sub(du).max(b0);
                let x1 = (w + r).saturating_sub(du).min(b1);
                if x0 >= x1 {
                    continue;
                }
                let (n, u0) = (x1 - x0, v * w + x0 + du - r);
                let ds = (du.abs_diff(r).pow(2) + v.abs_diff(y).pow(2)) as f32;
                let k = &mut k[..n];
                let g = guide.each_ref().map(|p| &p[y * w + x0..][..n]);
                let q = guide.each_ref().map(|p| &p[u0..][..n]);
                range_weights(k, g, q, (ks * ds).exp());
                for (o, k) in norm[x0 - b0..][..n].iter_mut().zip(&*k) {
                    *o += k;
                }
                for (o, s) in out.iter_mut().zip(src) {
                    let o = &mut o[i * w + x0..][..n];
                    for ((o, k), s) in o.iter_mut().zip(&*k).zip(&s[u0..][..n]) {
                        *o += k * s;
                    }
                }
            }
        }
        for p in out.iter_mut() {
            for (o, norm) in p[i * w + b0..i * w + b1].iter_mut().zip(&norm) {
                *o = (*o / norm).clamp(0.0, 1.0); // norm ≥ 1: có pixel tâm
            }
        }
    }
}

/// `k[x] = ws·exp(−|g − q|²/(2σ_r²))`.
#[allow(clippy::many_single_char_names)]
fn range_weights(k: &mut [f32], g: [&[f32]; 3], q: [&[f32]; 3], ws: f32) {
    let kr = -0.5 / JointBilateral::SIGMA_R.powi(2);
    let n = k.len();
    let ([g0, g1, g2], [q0, q1, q2]) = (g.map(|p| &p[..n]), q.map(|p| &p[..n]));
    for x in 0..n {
        let d = [q0[x] - g0[x], q1[x] - g1[x], q2[x] - g2[x]];
        k[x] = ws * exp_neg(kr * (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]));
    }
}

/// `eˣ` với x ≤ 0, sai số tuyệt đối < 3e-7: `f32::exp` là lời gọi hàm nên chặn vector hóa.
/// x < −87 kẹp về e⁻⁸⁷.
#[allow(clippy::many_single_char_names)]
fn exp_neg(x: f32) -> f32 {
    /// 1,5·2²³: cộng vào thì phần nguyên đã làm tròn nằm ở các bit thấp.
    const ROUND: f32 = 12_582_912.0;
    let x = if x > -87.0 { x } else { -87.0 }; // `max` xử lý NaN nên chậm hơn
    let t = x * std::f32::consts::LOG2_E;
    let n = t + ROUND;
    let f = (t - (n - ROUND)) * std::f32::consts::LN_2; // |f| ≤ ln2/2, chuỗi Taylor bậc 6
    let p = 1.0 / 24.0 + f * (1.0 / 120.0 + f * (1.0 / 720.0));
    let p = 1.0 + f * (1.0 + f * (0.5 + f * (1.0 / 6.0 + f * p)));
    p * f32::from_bits((n.to_bits() << 23).wrapping_add(127 << 23))
}

/// Chạy chuỗi REQ-M01-11 trên α đã kết hợp ở `plan.level`, trả vùng `roi = [x, y, w, h]`
/// (px ở `render_level`).
///
/// `plan.level != render_level` ⇒ `alpha` phải là toàn ảnh. Cùng level ⇒ có thể là tile kèm halo
/// (feather + smoother), `roi` khi đó tính theo góc của tile. `guide` cùng lưới với `alpha`,
/// chỉ đọc khi `refine.smooth > 0`.
#[must_use]
pub fn run_chain(
    alpha: &Plane,
    guide: &[[f32; 3]],
    mask: &Mask,
    smoother: &dyn EdgeAwareSmoother,
    plan: &FeatherPlan,
    render_level: u8,
    roi: [usize; 4],
) -> Plane {
    let filtered = filter(alpha, guide, mask, smoother, plan.sigma_px);
    finish(&filtered, mask, plan.level, render_level, roi)
}

/// Phần đầu của [`run_chain`] trên lưới của `alpha`: contrast → smooth → feather `sigma_px`.
pub(crate) fn filter(
    alpha: &Plane,
    guide: &[[f32; 3]],
    mask: &Mask,
    smoother: &dyn EdgeAwareSmoother,
    sigma_px: f32,
) -> Plane {
    let mut a = alpha.map(|a| contrast(a, mask.refine.contrast));
    if mask.refine.smooth > 0.0 {
        #[allow(clippy::cast_possible_truncation)] // kích thước ảnh < 2^32
        let (w, h) = (a.w as u32, a.h as u32);
        smoother.smooth(&mut a.data, guide, w, h, mask.refine.smooth);
    }
    blur(&a, sigma_px)
}

/// Phần cuối của [`run_chain`]: lấy vùng `roi` ở `render_level`, rồi invert → opacity.
pub(crate) fn finish(
    filtered: &Plane,
    mask: &Mask,
    level: u8,
    render_level: u8,
    roi: [usize; 4],
) -> Plane {
    let a = resample(filtered, level, render_level, roi);
    let opacity = f32::from(mask.opacity) / 100.0;
    a.map(|a| if mask.invert { 1.0 - a } else { a } * opacity)
}
