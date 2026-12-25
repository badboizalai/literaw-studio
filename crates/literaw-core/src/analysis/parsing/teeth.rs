//! Heuristic mask răng trong `mouth_inner` (SPEC-M04 REQ-M04-11, plan §2.8).
//!
//! `p_t = smoothstep(p40_L, p60_L, L) · smoothstep(0.30, 0.45, L) · (1 − smoothstep(0.04, 0.08, C))
//! · (1 − smoothstep(0.03, 0.06, a))` (Oklab, `C` = chroma, `a` = trục đỏ-lục để loại lưỡi/lợi),
//! sau đó mở/đóng hình thái 1 px local → feather 1 px local → rỗng nếu diện tích < 5% `mouth_inner`.
#![forbid(unsafe_code)]

use literaw_ai::parsing::smoothstep;

/// Ngưỡng diện tích tối thiểu của `teeth` so với `mouth_inner` (5%, REQ-M04-11).
pub const TEETH_MIN_AREA_RATIO: f32 = 0.05;

const MOUTH_INTERIOR_U8: u8 = 128;
const BRIGHT_FLOOR_LO: f32 = 0.30;
const BRIGHT_FLOOR_HI: f32 = 0.45;
const CHROMA_LO: f32 = 0.04;
const CHROMA_HI: f32 = 0.08;
const RED_A_LO: f32 = 0.03;
const RED_A_HI: f32 = 0.06;

#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn percentile_sorted(sorted: &[f32], p: f32) -> f32 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = (p.clamp(0.0, 1.0) * (sorted.len() - 1) as f32).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

/// Tính xác suất pixel răng trong `mouth_inner` từ Oklab `[L, a, b]` (plan §2.8,
/// `contracts/parsing_types.rs`). Giá trị luôn nằm trong `[0, 1]` và không vượt `mouth_inner / 255`.
#[must_use]
pub fn teeth_prob(oklab: &[[f32; 3]], mouth_inner: &[u8]) -> Vec<f32> {
    let len = oklab.len().min(mouth_inner.len());
    let mut out = vec![0.0f32; len];
    if len == 0 {
        return out;
    }

    let mut l_vals: Vec<f32> = Vec::new();
    for i in 0..len {
        if mouth_inner[i] >= MOUTH_INTERIOR_U8 && oklab[i].iter().all(|v| v.is_finite()) {
            l_vals.push(oklab[i][0]);
        }
    }
    if l_vals.is_empty() {
        for i in 0..len {
            if mouth_inner[i] > 0 && oklab[i].iter().all(|v| v.is_finite()) {
                l_vals.push(oklab[i][0]);
            }
        }
    }
    if l_vals.is_empty() {
        return out;
    }

    l_vals.sort_by(f32::total_cmp);
    let p40_l = percentile_sorted(&l_vals, 0.40);
    let p60_l = percentile_sorted(&l_vals, 0.60);

    for i in 0..len {
        let m_u8 = mouth_inner[i];
        if m_u8 == 0 {
            continue;
        }
        let lab = oklab[i];
        if !lab.iter().all(|v| v.is_finite()) {
            continue;
        }
        let [l, a, b] = lab;
        let chroma = a.hypot(b);
        let p_rel_l = smoothstep(p40_l, p60_l, l);
        let p_bright = smoothstep(BRIGHT_FLOOR_LO, BRIGHT_FLOOR_HI, l);
        let p_chroma = 1.0 - smoothstep(CHROMA_LO, CHROMA_HI, chroma);
        let p_not_red = 1.0 - smoothstep(RED_A_LO, RED_A_HI, a);
        let mouth_alpha = f32::from(m_u8) / 255.0;
        out[i] = (p_rel_l * p_bright * p_chroma * p_not_red * mouth_alpha).clamp(0.0, 1.0);
    }
    out
}

/// Co hình thái (erosion) 3×3 (bán kính 1 px local), kẹp biên.
fn morph_erode_3x3(src: &[f32], w: usize, h: usize) -> Vec<f32> {
    let mut out = vec![0.0f32; w * h];
    for y in 0..h {
        let y0 = y.saturating_sub(1);
        let y1 = (y + 1).min(h - 1);
        for x in 0..w {
            let x0 = x.saturating_sub(1);
            let x1 = (x + 1).min(w - 1);
            let mut v = 1.0f32;
            for ny in y0..=y1 {
                let row = ny * w;
                for nx in x0..=x1 {
                    v = v.min(src[row + nx]);
                }
            }
            out[y * w + x] = v;
        }
    }
    out
}

/// Giãn hình thái (dilation) 3×3 (bán kính 1 px local), kẹp biên.
fn morph_dilate_3x3(src: &[f32], w: usize, h: usize) -> Vec<f32> {
    let mut out = vec![0.0f32; w * h];
    for y in 0..h {
        let y0 = y.saturating_sub(1);
        let y1 = (y + 1).min(h - 1);
        for x in 0..w {
            let x0 = x.saturating_sub(1);
            let x1 = (x + 1).min(w - 1);
            let mut v = 0.0f32;
            for ny in y0..=y1 {
                let row = ny * w;
                for nx in x0..=x1 {
                    v = v.max(src[row + nx]);
                }
            }
            out[y * w + x] = v;
        }
    }
    out
}

/// Làm mềm (feather) 1 px local bằng lọc tách `[0.25, 0.5, 0.25]` theo hai chiều, kẹp biên.
fn feather_1px(src: &[f32], w: usize, h: usize) -> Vec<f32> {
    let mut tmp = vec![0.0f32; w * h];
    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            let xm = x.saturating_sub(1);
            let xp = (x + 1).min(w - 1);
            tmp[row + x] = 0.25 * src[row + xm] + 0.5 * src[row + x] + 0.25 * src[row + xp];
        }
    }
    let mut out = vec![0.0f32; w * h];
    for y in 0..h {
        let ym = y.saturating_sub(1) * w;
        let yc = y * w;
        let yp = (y + 1).min(h - 1) * w;
        for x in 0..w {
            out[yc + x] = 0.25 * tmp[ym + x] + 0.5 * tmp[yc + x] + 0.25 * tmp[yp + x];
        }
    }
    out
}

/// Tạo mask răng R8 trên plane cục bộ `(w × h)` (REQ-M04-11, plan §2.8):
/// `teeth_prob` → mở hình thái 1 px → đóng hình thái 1 px → feather 1 px → giao `mouth_inner`;
/// nếu diện tích răng `< 5%` diện tích `mouth_inner` → trả toàn bộ `0` (rỗng).
#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // giá trị đã kẹp [0, 255]
pub fn teeth_mask_local(oklab: &[[f32; 3]], mouth_inner: &[u8], w: u32, h: u32) -> Vec<u8> {
    let len = (w as usize).saturating_mul(h as usize);
    let mut out = vec![0u8; len];
    if w == 0 || h == 0 || oklab.len() != len || mouth_inner.len() != len {
        return out;
    }

    let raw = teeth_prob(oklab, mouth_inner);
    let (wu, hu) = (w as usize, h as usize);

    // Mở (erode → dilate) rồi đóng (dilate → erode) 1 px local, sau đó feather 1 px local.
    let opened = morph_dilate_3x3(&morph_erode_3x3(&raw, wu, hu), wu, hu);
    let closed = morph_erode_3x3(&morph_dilate_3x3(&opened, wu, hu), wu, hu);
    let feathered = feather_1px(&closed, wu, hu);

    let mut mouth_sum = 0.0f64;
    let mut teeth_sum = 0.0f64;
    for i in 0..len {
        let m_u8 = mouth_inner[i];
        mouth_sum += f64::from(m_u8);
        if m_u8 == 0 {
            continue;
        }
        let val = (feathered[i].clamp(0.0, 1.0) * 255.0).round() as u8;
        let clamped = val.min(m_u8);
        out[i] = clamped;
        teeth_sum += f64::from(clamped);
    }

    if mouth_sum <= 0.0 || teeth_sum < f64::from(TEETH_MIN_AREA_RATIO) * mouth_sum {
        out.fill(0);
    }
    out
}
