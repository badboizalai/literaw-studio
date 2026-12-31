//! Difference of Gaussians in log luminance (SPEC-P05 plan §5.3).

use rayon::prelude::*;

use super::PresenceConsts;
use crate::ops::pyramid::Plane;

const MIN_SIGMA_PX: f64 = 0.5;
const KERNEL_STD_DEVS: f64 = 3.0;

fn sigma1(long_edge_px: f64, k: &PresenceConsts) -> f64 {
    (f64::from(k.tex_sigma1_rel) * long_edge_px).max(MIN_SIGMA_PX)
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // nonnegative radius fits u32
pub(super) fn halo(long_edge_px: f64, k: &PresenceConsts) -> u32 {
    (KERNEL_STD_DEVS * (sigma1(long_edge_px, k) * f64::from(k.tex_ratio))).ceil() as u32
}

pub(in crate::nodes) fn apply(
    ell: &mut Plane,
    long_edge_px: f64,
    gain: impl Fn(usize) -> f32 + Sync,
    k: &PresenceConsts,
) {
    let sigma1 = sigma1(long_edge_px, k);
    let narrow = gaussian(ell, sigma1);
    let wide = gaussian(ell, sigma1 * f64::from(k.tex_ratio));
    ell.data.par_iter_mut().enumerate().for_each(|(i, value)| {
        let detail = narrow.data[i] - wide.data[i];
        let edge_weight = 1.0 / (1.0 + (detail / k.tex_edge_tau).powi(2));
        *value += gain(i) * edge_weight * detail;
    });
}

#[allow(clippy::cast_possible_truncation)] // kernel radius is bounded by the u32 image edge
pub(in crate::nodes) fn gaussian(src: &Plane, sigma: f64) -> Plane {
    let radius = (KERNEL_STD_DEVS * sigma).ceil() as i32;
    let mut kernel: Vec<_> = (-radius..=radius)
        .map(|offset| (-0.5 * (f64::from(offset) / sigma).powi(2)).exp())
        .collect();
    let sum: f64 = kernel.iter().sum();
    for weight in &mut kernel {
        *weight /= sum;
    }
    let horizontal = blur_axis(src, &kernel, radius, true);
    blur_axis(&horizontal, &kernel, radius, false)
}

#[allow(clippy::cast_possible_truncation)] // f64 accumulation, f32 plane
fn blur_axis(src: &Plane, kernel: &[f64], radius: i32, horizontal: bool) -> Plane {
    let data = (0..src.data.len())
        .into_par_iter()
        .map(|i| {
            let (x, y) = (i % src.w, i / src.w);
            (-radius..=radius)
                .zip(kernel)
                .map(|(offset, weight)| {
                    let (xx, yy) = if horizontal {
                        (x.saturating_add_signed(offset as isize).min(src.w - 1), y)
                    } else {
                        (x, y.saturating_add_signed(offset as isize).min(src.h - 1))
                    };
                    weight * f64::from(src.at(xx, yy))
                })
                .sum::<f64>() as f32
        })
        .collect();
    Plane {
        w: src.w,
        h: src.h,
        data,
    }
}
