//! SPEC-M01 T-M01-03 — chuỗi sau kết hợp (REQ-M01-11):
//! contrast → smooth → feather → invert → opacity.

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
    let mut a = alpha.map(|a| contrast(a, mask.refine.contrast));
    if mask.refine.smooth > 0.0 {
        #[allow(clippy::cast_possible_truncation)] // kích thước ảnh < 2^32
        let (w, h) = (a.w as u32, a.h as u32);
        smoother.smooth(&mut a.data, guide, w, h, mask.refine.smooth);
    }
    let a = resample(&blur(&a, plan.sigma_px), plan.level, render_level, roi);
    let opacity = f32::from(mask.opacity) / 100.0;
    a.map(|a| if mask.invert { 1.0 - a } else { a } * opacity)
}
