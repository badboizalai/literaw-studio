//! SkinBand v1: trọng số da theo band hue/chroma/lightness Oklab (SPEC-P05 plan §6).
pub use crate::nodes::presence::{SKIN_BAND_V1, SkinBand};
use crate::nodes::tone::smoothstep;

/// `w_skin = w_h · w_C · w_L` trên OkLCh, `h` tính bằng độ (giá trị bất kỳ).
#[must_use]
pub fn weight_oklch(l: f32, c: f32, h_deg: f32, b: &SkinBand) -> f32 {
    let d = (h_deg - b.h_center_deg).rem_euclid(360.0);
    let wh = 1.0 - smoothstep(b.h_core, b.h_edge, d.min(360.0 - d));
    let wc = smoothstep(b.c_lo.0, b.c_lo.1, c) * (1.0 - smoothstep(b.c_hi.0, b.c_hi.1, c));
    let wl = smoothstep(b.l_lo.0, b.l_lo.1, l) * (1.0 - smoothstep(b.l_hi.0, b.l_hi.1, l));
    wh * wc * wl
}
