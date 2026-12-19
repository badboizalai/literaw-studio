//! Output size for export resize (SPEC-P12 REQ-P12-12, BR-022). Pure function.
// Sides are ≤ 65000 px, so f64 holds them exactly; casts are range-checked by the rounding.
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]

use super::settings::{ResizeMode, ResizeSpec};

/// Half-up integer division for non-negative operands: `round(num / den)`.
fn round_div(num: u64, den: u64) -> u64 {
    (num * 2 + den) / (2 * den)
}

/// Output size `(w, h)` for a `src_w × src_h` image after crop.
/// Rounds half-up, every side ≥ 1 px. Without `allow_upscale`, any result larger than
/// the source in either side returns the source size unchanged.
#[must_use]
pub fn output_size(src_w: u32, src_h: u32, r: &ResizeSpec) -> (u32, u32) {
    let (sw, sh) = (u64::from(src_w.max(1)), u64::from(src_h.max(1)));
    let landscape = sw >= sh;
    let (ow, oh) = match r.mode {
        ResizeMode::None => return (src_w, src_h),
        ResizeMode::LongEdge { px } => {
            let (long, short) = if landscape { (sw, sh) } else { (sh, sw) };
            let p = u64::from(px.max(1));
            let other = round_div(short * p, long);
            if landscape { (p, other) } else { (other, p) }
        }
        ResizeMode::ShortEdge { px } => {
            let (long, short) = if landscape { (sw, sh) } else { (sh, sw) };
            let p = u64::from(px.max(1));
            let other = round_div(long * p, short);
            if landscape { (other, p) } else { (p, other) }
        }
        ResizeMode::WidthHeight { w, h } => {
            let (w, h) = (u64::from(w.max(1)), u64::from(h.max(1)));
            // Tighter bound wins: compare w/sw against h/sh without division.
            if w * sh <= h * sw {
                (w, round_div(sh * w, sw))
            } else {
                (round_div(sw * h, sh), h)
            }
        }
        ResizeMode::Percent { pct } => scaled(sw, sh, f64::from(pct) / 100.0),
        ResizeMode::Megapixels { mp } => {
            let s = (f64::from(mp) * 1e6 / (sw * sh) as f64).sqrt();
            scaled(sw, sh, s)
        }
    };
    let (ow, oh) = (ow.max(1), oh.max(1));
    if !r.allow_upscale && (ow > sw || oh > sh) {
        return (src_w, src_h);
    }
    (
        u32::try_from(ow).unwrap_or(u32::MAX),
        u32::try_from(oh).unwrap_or(u32::MAX),
    )
}

/// Uniform scale `s`, each side rounded half-up.
fn scaled(sw: u64, sh: u64, s: f64) -> (u64, u64) {
    let r = |v: u64| (v as f64 * s + 0.5).floor() as u64;
    (r(sw), r(sh))
}
