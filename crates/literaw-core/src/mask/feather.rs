//! SPEC-M01 T-M01-03 — feather Gauss, σ chuẩn hóa theo cạnh dài khung O (REQ-M01-12).
//!
//! Lưới level theo REQ-P11-01 (trung bình 2×2): tâm pixel `i` ở level `k` nằm tại
//! `(i + 0,5)·2^k` px L0.

use crate::ops::pyramid::Plane;

/// σ nhỏ nhất (px) ở level thô; dưới ngưỡng này tại L0 thì blur tại chỗ.
const SIGMA_MIN_PX: f32 = 4.0;

/// σ theo đơn vị ℓ: `0,02·(feather/100)²`.
#[must_use]
pub fn sigma_l(feather: u8) -> f32 {
    0.02 * (f32::from(feather) / 100.0).powi(2)
}

/// Level chạy chuỗi mask và σ (px) ở level đó.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FeatherPlan {
    pub level: u8,
    pub sigma_px: f32,
}

impl FeatherPlan {
    /// σ_L0 ≥ 4 px ⇒ level thô nhất còn σ_k ≥ 4 px, như nhau cho mọi level render;
    /// ngược lại ⇒ chính `render_level`. `o_long` = `max(W_O, H_O)` ở L0.
    #[must_use]
    #[allow(clippy::cast_precision_loss)] // cạnh ảnh < 2^24
    pub fn new(feather: u8, o_long: u32, render_level: u8) -> Self {
        let mut sigma_px = sigma_l(feather) * o_long as f32;
        if sigma_px < SIGMA_MIN_PX {
            return Self {
                level: render_level,
                sigma_px: sigma_px / 2f32.powi(render_level.into()),
            };
        }
        let mut level = 0;
        while sigma_px >= 2.0 * SIGMA_MIN_PX {
            sigma_px /= 2.0;
            level += 1;
        }
        Self { level, sigma_px }
    }

    /// Như [`Self::new`] nhưng không mịn hơn `render_level`: ở đó ảnh mịn hơn có thể không còn
    /// thường trú, và tile làm được tại chỗ với halo. `level > render_level` ⇒ cần pass toàn ảnh.
    #[must_use]
    pub fn for_render(feather: u8, o_long: u32, render_level: u8) -> Self {
        let plan = Self::new(feather, o_long, render_level);
        if plan.level >= render_level {
            return plan;
        }
        Self {
            level: render_level,
            sigma_px: plan.sigma_px / 2f32.powi((render_level - plan.level).into()),
        }
    }

    /// `⌈3σ⌉` px ở [`Self::level`].
    #[must_use]
    pub fn halo(&self) -> u32 {
        radius(self.sigma_px)
    }
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // σ hữu hạn, ≥ 0
fn radius(sigma: f32) -> u32 {
    (3.0 * sigma).ceil() as u32
}

/// Gauss tách được, bán kính `⌈3σ⌉`, nhân chuẩn hóa, biên kẹp. σ = 0 ⇒ đồng nhất.
#[must_use]
#[allow(clippy::cast_precision_loss)] // bán kính nhỏ
pub fn blur(p: &Plane, sigma: f32) -> Plane {
    let r = radius(sigma) as usize;
    if r == 0 {
        return p.clone();
    }
    let mut k: Vec<f32> = (0..=2 * r)
        .map(|i| (-0.5 * ((i as f32 - r as f32) / sigma).powi(2)).exp())
        .collect();
    let sum: f32 = k.iter().sum();
    for v in &mut k {
        *v /= sum;
    }
    let conv = |c: usize, n: usize, f: &dyn Fn(usize) -> f32| -> f32 {
        k.iter()
            .enumerate()
            .map(|(i, k)| k * f((c + i).saturating_sub(r).min(n - 1)))
            .sum()
    };
    let tmp = Plane::from_fn(p.w, p.h, |x, y| conv(x, p.w, &|i| p.at(i, y)));
    Plane::from_fn(p.w, p.h, |x, y| {
        conv(y, p.h, &|i| tmp.at(x, i)).clamp(0.0, 1.0)
    })
}

/// Lấy vùng `[x, y, w, h]` (px ở level `to`) từ plane ở level `from`. Lên mịn hơn: bicubic
/// Catmull-Rom, biên kẹp, kết quả kẹp [0,1]. Xuống thô hơn: trung bình khối như pyramid
/// (REQ-P11-01) để preview ≡ export thu nhỏ. Cùng level ⇒ cắt nguyên trị.
#[must_use]
#[allow(clippy::cast_precision_loss)] // khối ≤ 16×16
pub fn resample(src: &Plane, from: u8, to: u8, [x0, y0, w, h]: [usize; 4]) -> Plane {
    if from == to {
        return src.crop(x0, y0, w, h);
    }
    if from < to {
        let n = 1usize << (to - from);
        return Plane::from_fn(w, h, |x, y| {
            let sum: f32 = (0..n * n)
                .map(|i| {
                    let (sx, sy) = ((x0 + x) * n + i % n, (y0 + y) * n + i / n);
                    src.at(sx.min(src.w - 1), sy.min(src.h - 1))
                })
                .sum();
            sum / (n * n) as f32
        });
    }
    let scale = 1.0 / 2f32.powi((from - to).into());
    let xs = axis(x0, w, src.w, scale);
    let ys = axis(y0, h, src.h, scale);
    Plane::from_fn(w, h, |x, y| {
        let row = |j: usize| -> f32 { xs[x].iter().map(|&(i, k)| k * src.at(i, j)).sum() };
        let v: f32 = ys[y].iter().map(|&(j, k)| k * row(j)).sum();
        v.clamp(0.0, 1.0)
    })
}

/// 4 cặp (chỉ số nguồn đã kẹp, trọng số Catmull-Rom) cho mỗi pixel đích `start..start + len`.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::many_single_char_names
)] // chỉ số < 2^24
fn axis(start: usize, len: usize, n: usize, scale: f32) -> Vec<[(usize, f32); 4]> {
    (start..start + len)
        .map(|i| {
            let u = (i as f32 + 0.5) * scale - 0.5;
            let t = u - u.floor();
            let (t2, t3) = (t * t, t * t * t);
            let k = [
                0.5 * (-t3 + 2.0 * t2 - t),
                0.5 * (3.0 * t3 - 5.0 * t2 + 2.0),
                0.5 * (-3.0 * t3 + 4.0 * t2 + t),
                0.5 * (t3 - t2),
            ];
            let base = u.floor() as isize - 1;
            std::array::from_fn(|j| {
                let i = base.saturating_add_unsigned(j).max(0).cast_unsigned();
                (i.min(n - 1), k[j])
            })
        })
        .collect()
}
