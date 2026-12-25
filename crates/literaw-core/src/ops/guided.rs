//! SPEC-P05 T-P05-11 — Fast Guided Filter CPU (He, Sun, Tang 2010/2013; He & Sun 2015), plan §4.2.
//!
//! Dùng chung cho N08 (Tone vùng tự dẫn), N10 Clarity (tự dẫn) và N10 Dehaze (dẫn chéo).

use crate::ops::pyramid::Plane;

/// Bán kính tối đa ở lưới giảm mẫu (`r_s ≤ 16` để khớp shared memory GPU `box_h`/`box_v`, plan §4.2).
pub const MAX_BOX_RADIUS_SUBSAMPLED: f32 = 16.0;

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
    #[must_use]
    pub fn sample_ab(&self, _full_x: usize, _full_y: usize) -> [f32; 2] {
        [0.0, 0.0]
    }

    /// Tính lớp nền `B(x) = ↑bilinear(ā)(x)·guide(x) + ↑bilinear(b̄)(x)`.
    #[must_use]
    pub fn eval_base(&self, _full_x: usize, _full_y: usize, _guide_val: f32) -> f32 {
        0.0
    }

    /// Tính lớp nền khi dịch exposure thuần `delta_ev`: `b̄' = b̄ + (1 − ā)·Δ ⇒ B' = B + Δ` (plan §10.1).
    #[must_use]
    pub fn eval_base_shifted(
        &self,
        _full_x: usize,
        _full_y: usize,
        _guide_val: f32,
        _delta_ev: f32,
    ) -> f32 {
        0.0
    }

    /// Trả lưới hệ số đã dịch exposure `Δ`: `ā' = ā`, `b̄' = b̄ + (1 − ā)·Δ` (plan §10.1).
    #[must_use]
    pub fn shift_exposure(&self, _delta_ev: f32) -> Self {
        Self {
            s: self.s,
            w: self.w,
            h: self.h,
            ab: vec![[0.0, 0.0]; self.ab.len()],
        }
    }

    /// Áp lưới hệ số lên toàn bộ mặt phẳng `guide`.
    #[must_use]
    pub fn apply_plane(&self, guide: &Plane) -> Plane {
        Plane::new(guide.w, guide.h, 0.0)
    }

    /// Áp lưới hệ số kèm dịch exposure `delta_ev` lên toàn bộ mặt phẳng `guide`.
    #[must_use]
    pub fn apply_plane_shifted(&self, guide: &Plane, _delta_ev: f32) -> Plane {
        Plane::new(guide.w, guide.h, 0.0)
    }

    /// Dung lượng bộ nhớ (byte) của mảng hệ số `ab`.
    #[must_use]
    pub fn byte_size(&self) -> usize {
        self.ab.len() * size_of::<[f32; 2]>()
    }
}

/// Hệ số giảm mẫu `s = 2^⌈log2(max(1, r_px / 16))⌉` (plan §4.2).
#[must_use]
pub fn subsample_factor(_r_px: f32) -> u32 {
    1
}

/// Bán kính box filter trên lưới giảm mẫu: `round(r_px / s)`, kẹp `[0, 16]`.
#[must_use]
pub fn box_radius_subsampled(_r_px: f32, _s: u32) -> usize {
    0
}

/// Box filter tách được 2D bán kính `r` (kẹp biên, tổng chạy f64 theo hàng — plan §12).
#[must_use]
pub fn box_filter_plane(src: &Plane, _r: usize) -> Plane {
    Plane::new(src.w, src.h, 0.0)
}

/// Tính hệ số thô `(a, b)` trước bước làm mượt `box_r_s` trên lưới giảm mẫu `s`.
#[must_use]
pub fn guided_raw_ab(_guide: &Plane, _src: &Plane, _r_px: f32, _eps: f32) -> GuidedCoefGrid {
    GuidedCoefGrid {
        s: 1,
        w: 0,
        h: 0,
        ab: Vec::new(),
    }
}

/// Fast guided filter dẫn chéo (`guide` dẫn cho `src`), trả lưới `(ā, b̄)`.
#[must_use]
pub fn guided_coefs_cross(_guide: &Plane, _src: &Plane, _r_px: f32, _eps: f32) -> GuidedCoefGrid {
    GuidedCoefGrid {
        s: 1,
        w: 0,
        h: 0,
        ab: Vec::new(),
    }
}

/// Fast guided filter tự dẫn (`guide = src = ℓ`), trả lưới `(ā, b̄)` (plan §4.2).
#[must_use]
pub fn guided_coefs(_l: &Plane, _r_px: f32, _eps: f32) -> GuidedCoefGrid {
    GuidedCoefGrid {
        s: 1,
        w: 0,
        h: 0,
        ab: Vec::new(),
    }
}
