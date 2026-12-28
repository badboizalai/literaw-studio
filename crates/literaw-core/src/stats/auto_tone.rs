//! SPEC-P05 T-P05-22 — Auto tone v0 (REQ-P05-19, plan §8): statistics of `ℓ = log2(Y / 0.1845)`.

use serde_json::{Value, json};

use crate::nodes::tone::{GREY, Y_REC2020};

const BINS: usize = 1024;
const L_MIN: f64 = -16.0;
const L_MAX: f64 = 12.0;
const KEY_GAIN: f64 = 0.85;
const EV_CLAMP: f64 = 3.0;
const CENTER_SIGMA: f64 = 0.35;
const FACE_WEIGHT: f64 = 3.0;

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)] // clamped to the bin range
fn bin(l: f64) -> usize {
    (((l - L_MIN) / (L_MAX - L_MIN) * BINS as f64).max(0.0) as usize).min(BINS - 1)
}

/// Proposed `ParamPatch` for an L3 N07 output rendered with `ev = 0` (working linear RGB,
/// `A != 0` = clipped, row-major, `width` pixels per row). `faces` are `[x, y, w, h]` in pixels of
/// that image. An image with no usable pixel gives an empty patch.
#[must_use]
#[allow(clippy::cast_precision_loss)] // pixel coordinates
pub fn auto_tone(rgba: &[[f32; 4]], width: usize, faces: &[[f32; 4]], include_wb: bool) -> Value {
    let width = width.max(1);
    let (cx, cy) = (width as f64 / 2.0, rgba.len().div_ceil(width) as f64 / 2.0);
    let half_diag = cx.hypot(cy);
    let samples: Vec<(f64, f64)> = rgba
        .iter()
        .enumerate()
        .filter_map(|(i, &[r, g, b, a])| {
            let y = Y_REC2020[0] * r + Y_REC2020[1] * g + Y_REC2020[2] * b;
            if a != 0.0 || !y.is_finite() {
                return None;
            }
            let l = (f64::from(y.max(0.0)) / f64::from(GREY)).log2().max(L_MIN);
            let (px, py) = ((i % width) as f64 + 0.5, (i / width) as f64 + 0.5);
            let r = (px - cx).hypot(py - cy) / half_diag;
            let mut w = (-r * r / (2.0 * CENTER_SIGMA * CENTER_SIGMA)).exp();
            if faces.iter().any(|&[x, y, fw, fh]| {
                (f64::from(x)..f64::from(x + fw)).contains(&px)
                    && (f64::from(y)..f64::from(y + fh)).contains(&py)
            }) {
                w *= FACE_WEIGHT;
            }
            Some((l, w))
        })
        .collect();

    let mut hist = [0.0_f64; BINS];
    for &(l, w) in &samples {
        hist[bin(l)] += w;
    }
    let total: f64 = hist.iter().sum();
    if total <= 0.0 {
        return json!({});
    }
    let percentile = |q: f64| {
        let mut acc = 0.0;
        let at = hist.iter().position(|&w| {
            acc += w;
            acc >= q * total
        });
        L_MIN + (at.unwrap_or(BINS - 1) as f64 + 0.5) * (L_MAX - L_MIN) / BINS as f64
    };

    let range = bin(percentile(0.01))..=bin(percentile(0.99));
    let (sum, weight) = samples
        .iter()
        .filter(|(l, _)| range.contains(&bin(*l)))
        .fold((0.0, 0.0), |(s, n), &(l, w)| (s + w * l, n + w));
    let key = sum / weight;

    let p99 = percentile(0.99);
    let mut ev = (-KEY_GAIN * key).clamp(-EV_CLAMP, EV_CLAMP);
    if p99 + ev > 4.0 {
        ev -= 0.5 * (p99 + ev - 4.0);
    }
    let ev = (ev * 20.0).round() / 20.0;

    let at = |q| percentile(q) + ev;
    #[allow(clippy::cast_possible_truncation)] // every value is clamped to a slider range
    let slider = |v: f64| v.round() as i16;
    let mut patch = json!({
        "exposure": { "ev": ev },
        "tone": {
            "highlights": -slider((30.0 * (at(0.995) - 3.5)).clamp(0.0, 70.0)),
            "shadows": slider((20.0 * (-4.5 - at(0.05))).clamp(0.0, 60.0)),
            "whites": slider((15.0 * (3.0 - at(0.999))).clamp(-20.0, 25.0)),
            "blacks": -slider((10.0 * (at(0.005) + 7.0)).clamp(0.0, 20.0)),
            "contrast": slider((10.0 * (5.5 - (at(0.90) - at(0.10)))).clamp(-30.0, 30.0)),
        },
    });
    if include_wb {
        patch["wb"] = json!({ "mode": "auto" });
    }
    patch
}
