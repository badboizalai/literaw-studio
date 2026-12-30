//! Weighted voting: every hole pixel averages the source patches that cover it.

use rayon::prelude::*;

use super::{
    R,
    nnf::Field,
    pyramid::{Level, Target},
};

/// Keeps γ^(−distance) above zero in f64 at the default γ.
const MAX_DISTANCE: f64 = 2_000.0;

/// Replace the hole estimate with `Σ w·source / Σ w`, `w = exp(−d/2σ²)·γ^(−boundary distance)`.
///
/// σ² is the 75th percentile of the patch distances (Wexler et al.). Each pixel gathers
/// its votes in raster order, so the sum does not depend on scheduling.
pub(super) fn vote(level: &Level<'_>, target: &mut Target, field: &Field, gamma: f32) {
    let mut distances: Vec<u64> = field
        .matches
        .iter()
        .filter(|m| m.source().is_some())
        .map(|m| m.distance)
        .collect();
    if distances.is_empty() {
        return;
    }
    let rank = distances.len() * 3 / 4;
    let variance = (*distances.select_nth_unstable(rank).1).max(1) as f64;
    let falloff = f64::from(gamma).ln();
    let weights: Vec<f64> = field
        .matches
        .par_iter()
        .enumerate()
        .map(|(i, m)| {
            let depth = target.distance_px(i).min(MAX_DISTANCE);
            (-(m.distance as f64) / (2.0 * variance) - depth * falloff).exp()
        })
        .collect();

    let (w, h, distance) = (target.w, target.h, &target.distance);
    target
        .colour
        .par_iter_mut()
        .enumerate()
        .filter(|(i, _)| distance[*i] > 0)
        .for_each(|(i, colour)| {
            let (x, y) = (i % w, i / w);
            let (mut sum, mut total) = ([0.0f64; 3], 0.0f64);
            for qy in y.saturating_sub(R)..(y + R + 1).min(h) {
                for qx in x.saturating_sub(R)..(x + R + 1).min(w) {
                    let q = qy * w + qx;
                    let Some(source) = field.matches[q].source() else {
                        continue;
                    };
                    let s = 3 * (source + y * level.w + x - qy * level.w - qx);
                    let weight = weights[q];
                    total += weight;
                    for (sum, &v) in sum.iter_mut().zip(&level.px[s..s + 3]) {
                        *sum += weight * f64::from(v);
                    }
                }
            }
            if total > 0.0 {
                *colour = sum.map(|v| (v / total) as f32);
            }
        });
}
