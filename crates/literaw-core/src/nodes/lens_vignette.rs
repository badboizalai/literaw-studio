//! SPEC-P10 T-P10-10 — N02 vignette trên CFA (REQ-P10-07): nhân mọi photosite với g(r) = clamp(max(V,0,125)^(−v), 1/8, 8).
//! Tọa độ photosite là (x, y) nguyên trong ảnh S; GPU (`shaders/geom/vignette.wgsl`) dùng cùng quy ước.
use crate::geom::{GeomConsts, VignetteParamsGpu};
use crate::optics::{LensResolved, VignetteModel};

impl VignetteParamsGpu {
    /// Uniform N02 cho ảnh S cỡ `size` px mà `lens` đã tính theo; không có dữ liệu vignette ⇒ tắt.
    #[must_use]
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // uniform là f32
    pub fn of_lens(lens: Option<&LensResolved>, size: (u32, u32)) -> Self {
        let model = lens.and_then(|l| Some((l, l.vignette.as_ref()?)));
        let [k1, k2, k3] = model.map_or([0.0; 3], |(_, m)| m.k.map(|k| k as f32));
        Self {
            center: [(size.0 as f32 - 1.0) / 2.0, (size.1 as f32 - 1.0) / 2.0],
            r_norm: model.map_or(1.0, |(l, _)| l.r_norm_vig_px as f32),
            v: model.map_or(0.0, |(l, _)| l.v_vig as f32),
            k: [k1, k2, k3, 0.0],
            enabled: u32::from(model.is_some()),
            _pad: [0; 3],
        }
    }
}

/// Gain g(r) với v = lens.vignette/100 ∈ [0, 2]; `radius` đã chuẩn hóa theo R_n_vig.
#[must_use]
#[allow(clippy::cast_possible_truncation)] // shortcut: giá trị đã kẹp trong [1/8, 8] nên f32 đủ.
pub fn vignette_gain(model: &VignetteModel, radius: f64, strength: f64) -> f32 {
    let gain_min = f64::from(GeomConsts::VIGNETTE_GAIN_MIN);
    let gain_max = f64::from(GeomConsts::VIGNETTE_GAIN_MAX);
    let base = model.eval(radius).max(gain_min);
    base.powf(-strength).clamp(gain_min, gain_max) as f32
}

/// Áp vignette in-place lên lưới CFA `width × height` (f32, row-major). `enabled = 0` hoặc `v = 0` ⇒ không đổi gì.
#[allow(clippy::cast_precision_loss)] // shortcut: toạ độ photosite < 2^24 px nên f64 biểu diễn chính xác.
pub fn apply_vignette_cfa(cfa: &mut [f32], width: usize, height: usize, p: &VignetteParamsGpu) {
    debug_assert_eq!(cfa.len(), width * height);
    if p.enabled == 0 || p.v == 0.0 {
        return;
    }
    let model = VignetteModel {
        k: [f64::from(p.k[0]), f64::from(p.k[1]), f64::from(p.k[2])],
    };
    let center_x = f64::from(p.center[0]);
    let center_y = f64::from(p.center[1]);
    let norm = f64::from(p.r_norm);
    let strength = f64::from(p.v);
    for (index, sample) in cfa.iter_mut().enumerate() {
        let x = (index % width) as f64;
        let y = (index / width) as f64;
        let radius = ((x - center_x).powi(2) + (y - center_y).powi(2)).sqrt() / norm;
        *sample *= vignette_gain(&model, radius, strength);
    }
}
