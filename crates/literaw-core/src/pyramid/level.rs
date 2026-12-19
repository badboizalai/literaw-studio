//! `select_level` — hàm thuần chọn bậc pyramid (REQ-P11-06). Không I/O.

use crate::graph::Quality;

const MAX_LEVEL: u8 = 4;

/// Bậc pyramid (0..=4) hoặc tile L0 khi zoom ≥ 100 %.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LevelChoice {
    Pyramid(u8),
    L0Tiles,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewQuality {
    Auto,
    Low,
    Medium,
    High,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GpuTier {
    A,
    B,
    C,
}

#[derive(Clone, Copy, Debug)]
pub struct LevelInput {
    /// Kích thước ảnh sau crop.
    pub image_w: u32,
    pub image_h: u32,
    pub canvas_css_w: f32,
    pub canvas_css_h: f32,
    pub dpr: f32,
    /// 1.0 = 100 % pixel thiết bị; giá trị fit đã được tính trước.
    pub zoom: f32,
    pub quality: Quality,
    pub pref: PreviewQuality,
    pub tier: GpuTier,
}

/// `level = clamp(floor(log2(s)) + q + pref, 0, 4)` với `s = 1/zoom`; sau đó hạ bậc tới khi
/// kích thước level ≥ min(ảnh·zoom, canvas) theo pixel thiết bị.
#[must_use]
pub fn select_level(i: &LevelInput) -> LevelChoice {
    if !(i.zoom.is_finite() && i.zoom > 0.0) {
        return LevelChoice::Pyramid(MAX_LEVEL); // zoom không hợp lệ → bậc rẻ nhất
    }
    if i.zoom >= 1.0 {
        return LevelChoice::L0Tiles;
    }
    // floor(log2(1/zoom)) bằng cách chia đôi; zoom < 1 nên base ≥ 0, chặn trên để vòng lặp hữu hạn.
    let mut base = 0_i32;
    let mut t = 1.0 / f64::from(i.zoom);
    while t >= 2.0 && base < 8 {
        t *= 0.5;
        base += 1;
    }
    let q = i32::from(i.quality == Quality::Interactive);
    let pref = match resolve_pref(i.pref, i.tier) {
        PreviewQuality::Low => 1,
        PreviewQuality::High => -1,
        _ => 0,
    };
    let mut level =
        u8::try_from((base + q + pref).clamp(0, i32::from(MAX_LEVEL))).unwrap_or(MAX_LEVEL);

    let need_w = (f64::from(i.image_w) * f64::from(i.zoom))
        .min((f64::from(i.canvas_css_w) * f64::from(i.dpr)).ceil());
    let need_h = (f64::from(i.image_h) * f64::from(i.zoom))
        .min((f64::from(i.canvas_css_h) * f64::from(i.dpr)).ceil());
    while level > 0 {
        let d = 1u32 << level;
        if f64::from(i.image_w.div_ceil(d)) >= need_w && f64::from(i.image_h.div_ceil(d)) >= need_h
        {
            break;
        }
        level -= 1;
    }
    LevelChoice::Pyramid(level)
}

/// `auto` → Med cho Tier A/B, Low cho Tier C (REQ-P11-13).
fn resolve_pref(p: PreviewQuality, tier: GpuTier) -> PreviewQuality {
    match (p, tier) {
        (PreviewQuality::Auto, GpuTier::C) => PreviewQuality::Low,
        (PreviewQuality::Auto, _) => PreviewQuality::Medium,
        (other, _) => other,
    }
}
