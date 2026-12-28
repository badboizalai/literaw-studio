//! Midtone contrast in log luminance (SPEC-P05 plan §5.2); guided base only behind CHG-0076 flag.

use rayon::prelude::*;

use super::PresenceConsts;
#[cfg(feature = "patent-review-filters")]
use crate::ops::guided::guided_coefs;
use crate::ops::pyramid::Plane;

#[allow(clippy::cast_possible_truncation)] // guided-filter radius is f32
pub(super) fn apply(
    ell: &mut Plane,
    long_edge_px: f64,
    gain: impl Fn(usize) -> f32 + Sync,
    k: &PresenceConsts,
) {
    let radius = (f64::from(k.clar_r_rel) * long_edge_px) as f32;
    #[cfg(feature = "patent-review-filters")]
    let base = guided_coefs(ell, radius, k.clar_eps);
    // shortcut: nền Gauss không giữ biên (có halo), O(r) mỗi pixel; T-P05-31 thay bằng bilateral grid.
    #[cfg(not(feature = "patent-review-filters"))]
    let base = super::texture::gaussian(ell, f64::from(radius) / 2.0);
    #[cfg(feature = "patent-review-filters")]
    let width = ell.w;
    ell.data.par_iter_mut().enumerate().for_each(|(i, value)| {
        #[cfg(feature = "patent-review-filters")]
        let background = base.eval_base(i % width, i / width, *value);
        #[cfg(not(feature = "patent-review-filters"))]
        let background = base.data[i];
        let midtone = (-0.5 * (background / k.clar_mid_sigma).powi(2)).exp();
        *value += gain(i) * midtone * (*value - background);
    });
}
