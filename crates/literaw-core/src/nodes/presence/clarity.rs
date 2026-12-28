//! Midtone contrast in log luminance (SPEC-P05 plan §5.2) over the bilateral-grid base shared with
//! N08; the guided base only exists behind the CHG-0076 flag.

use rayon::prelude::*;
use tokio_util::sync::CancellationToken;

use super::PresenceConsts;
use crate::graph::exec_cpu::ExecError;
#[cfg(not(feature = "patent-review-filters"))]
use crate::ops::bilateral_grid::BilateralGrid;
#[cfg(feature = "patent-review-filters")]
use crate::ops::guided::guided_coefs;
use crate::ops::pyramid::Plane;

/// Smallest grid step in pixels, as in N08.
#[cfg(not(feature = "patent-review-filters"))]
const MIN_STEP: u32 = 2;

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // radius and size fit u32
pub(super) fn apply(
    ell: &mut Plane,
    long_edge_px: f64,
    gain: impl Fn(usize) -> f32 + Sync,
    k: &PresenceConsts,
    cancel: &CancellationToken,
) -> Result<(), ExecError> {
    let radius = f64::from(k.clar_r_rel) * long_edge_px;
    let width = ell.w;
    #[cfg(feature = "patent-review-filters")]
    let base = {
        if cancel.is_cancelled() {
            return Err(ExecError::Cancelled);
        }
        guided_coefs(ell, radius as f32, k.clar_eps)
    };
    // The grid's 0.5 EV range step is √clar_eps, the guided filter's edge threshold.
    #[cfg(not(feature = "patent-review-filters"))]
    let base = BilateralGrid::build(
        [width as u32, ell.h as u32],
        ((radius / 2.0).ceil() as u32).max(MIN_STEP),
        |x, y| ell.at(x as usize, y as usize),
        cancel,
    )?;
    ell.data.par_iter_mut().enumerate().for_each(|(i, value)| {
        let (x, y) = (i % width, i / width);
        #[cfg(feature = "patent-review-filters")]
        let background = base.eval_base(x, y, *value);
        #[cfg(not(feature = "patent-review-filters"))]
        let background = base.slice(x as u32, y as u32, *value);
        let midtone = (-0.5 * (background / k.clar_mid_sigma).powi(2)).exp();
        *value += gain(i) * midtone * (*value - background);
    });
    Ok(())
}
