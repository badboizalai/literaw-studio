//! Guided midtone contrast in log luminance (SPEC-P05 plan §5.2).

use rayon::prelude::*;

use super::PresenceConsts;
use crate::ops::{guided::guided_coefs, pyramid::Plane};

#[allow(clippy::cast_possible_truncation)] // guided-filter radius is f32
pub(super) fn apply(
    ell: &mut Plane,
    long_edge_px: f64,
    gain: impl Fn(usize) -> f32 + Sync,
    k: &PresenceConsts,
) {
    let radius = (f64::from(k.clar_r_rel) * long_edge_px) as f32;
    let base = guided_coefs(ell, radius, k.clar_eps);
    let width = ell.w;
    ell.data.par_iter_mut().enumerate().for_each(|(i, value)| {
        let background = base.eval_base(i % width, i / width, *value);
        let midtone = (-0.5 * (background / k.clar_mid_sigma).powi(2)).exp();
        *value += gain(i) * midtone * (*value - background);
    });
}
