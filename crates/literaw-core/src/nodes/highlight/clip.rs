//! `hl_reconstruct = clip` (plan §3): pixel có bit clip bị kẹp mọi kênh về mức clip nhỏ nhất.

use super::super::demosaic::normalize::NormMosaic;
use super::super::demosaic::{CLIP_FRAC, clip_bits};

/// `rgb` miền `×wb_ref`, cùng cỡ `mosaic`; `x'_c = min(x_c, L_min)` khi A ≠ 0.
pub fn apply(mosaic: &NormMosaic<'_>, rgb: &mut [[f32; 3]]) {
    let [r, g, b] = mosaic.wb_ref;
    let l_min = CLIP_FRAC * r.min(g).min(b);
    let w = mosaic.width.cast_signed();
    for (i, px) in (0_i32..).zip(rgb) {
        // Cùng khối 3×3 mà finalize dùng cho kênh A.
        if clip_bits(mosaic, i % w - 1, i / w - 1, 3) != 0 {
            *px = px.map(|v| v.min(l_min));
        }
    }
}
