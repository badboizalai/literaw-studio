//! REQ-M06-06 — deterministic multi-scale exemplar Remove.
//!
//! Clean-room from Wexler, Shechtman and Irani (2007) for the EM completion and
//! Barnes et al. (2009) for the randomized nearest-neighbour field. Every random draw
//! depends only on the op id, level, iteration and pixel, and every parallel step writes
//! only its own output, so the thread count cannot change a bit.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::many_single_char_names
)]

mod nnf;
mod pyramid;
mod vote;

use super::{
    CancelToken, ClassicInpaintParams, HealError, RoiAlpha, RoiImage,
    clone::{copy_roi, invalid},
};
use nnf::Field;
use pyramid::{Level, Target};

/// Pixels with more alpha than this are rebuilt, as in the Poisson domain.
const HOLE_ALPHA: f32 = 0.01;
const FORBIDDEN_ALPHA: f32 = 0.5;
const PATCH: usize = 7;
/// Patch radius.
const R: usize = PATCH / 2;
/// A source patch used more often than this counts as repeated (AC-M06-06).
const REUSE_LIMIT: usize = 20;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClassicStats {
    pub levels: u32,
    /// Share of filled patches whose source patch serves more than 20 of them. It is never
    /// below the share of source patches used more than 20 times.
    pub reused_over_20: f64,
}

/// Rebuild `hole > 0.01` from the rest of the ROI, then blend it by the hole alpha.
///
/// Pass the ROI crop: the hole's bounding box grown by `max(64 px, 2 × its long side)`.
/// Pixels beyond that margin, in `hole` or in `forbidden` (`alpha >= 0.5`: other holes,
/// M04 `protect`) are never copied. Patches are compared in Oklab as if `img` were linear
/// sRGB; the colours written are averages of `img` itself, in its own space.
///
/// # Errors
/// Returns `no_source` when no clean 7×7 patch is available, and an error for invalid
/// input, cancellation or allocation failure.
pub fn remove_classic(
    img: &RoiImage,
    hole: &RoiAlpha,
    forbidden: Option<&RoiAlpha>,
    op_id: &str,
    params: &ClassicInpaintParams,
    cancel: &dyn CancelToken,
) -> Result<(RoiImage, ClassicStats), HealError> {
    check_cancel(cancel)?;
    validate(img, hole, forbidden, params)?;
    let mut stats = ClassicStats {
        levels: 0,
        reused_over_20: 0.0,
    };
    let Some(mut level) = Level::from_roi(img, hole, forbidden)? else {
        return Ok((copy_roi(img)?, stats));
    };
    if !level.has_source() {
        return Err(invalid("source", "no_source"));
    }

    let mut levels = Vec::new();
    loop {
        check_cancel(cancel)?;
        let target = Target::new(&level)?;
        let small = target.inscribed_radius() <= f64::from(params.coarse_hole_r);
        let next = if small {
            None
        } else {
            Some(level.downsample()?).filter(Level::has_source)
        };
        levels.push((level, target));
        match next {
            Some(next) => level = next,
            None => break,
        }
    }
    stats.levels = levels.len() as u32;

    let coarsest = levels.len() - 1;
    let mut previous: Option<(Field, Target, [usize; 2])> = None;
    // Popping frees each coarse level before the next, larger one allocates its features.
    while let Some((level, mut target)) = levels.pop() {
        check_cancel(cancel)?;
        let index = levels.len();
        let mut field = if let Some((coarse, coarse_target, size)) = previous.take() {
            let field = Field::upsample(&level, &target, &coarse, &coarse_target, size, op_id)?;
            vote::vote(&level, &mut target, &field, params.gamma);
            field
        } else {
            target.laplace_fill();
            Field::random(&level, &target, op_id)?
        };
        let mut features = nnf::Features::new(&level)?;
        for iter in 0..em_iters(params, index, coarsest) {
            features.update(&level, &target);
            let key = nnf::seed(op_id, index as u32, iter);
            field.search(&level, &target, &features, &key, params, cancel)?;
            vote::vote(&level, &mut target, &field, params.gamma);
        }
        previous = Some((field, target, [level.w, level.h]));
    }

    check_cancel(cancel)?;
    let mut out = copy_roi(img)?;
    if let Some((field, target, _)) = previous {
        stats.reused_over_20 = field.reused_over(REUSE_LIMIT);
        for (i, &distance) in target.distance.iter().enumerate() {
            if distance > 0 {
                let p = target.pixel(i, img.w as usize);
                let a = f64::from(hole.a[p]);
                for (dst, &fill) in out.px[3 * p..][..3].iter_mut().zip(&target.colour[i]) {
                    *dst = ((1.0 - a) * f64::from(*dst) + a * f64::from(fill)) as f32;
                }
            }
        }
    }
    Ok((out, stats))
}

/// Linear from the coarsest level (10) down to the finest (4).
fn em_iters(params: &ClassicInpaintParams, index: usize, coarsest: usize) -> u32 {
    if coarsest == 0 {
        return params.em_iters_coarse;
    }
    let t = index as f64 / coarsest as f64;
    let (fine, coarse) = (
        f64::from(params.em_iters_fine),
        f64::from(params.em_iters_coarse),
    );
    (fine + t * (coarse - fine)).round() as u32
}

fn validate(
    img: &RoiImage,
    hole: &RoiAlpha,
    forbidden: Option<&RoiAlpha>,
    p: &ClassicInpaintParams,
) -> Result<(), HealError> {
    let pixels = (img.w as usize)
        .checked_mul(img.h as usize)
        .filter(|&n| n > 0 && n < u32::MAX as usize);
    if pixels.is_none()
        || pixels.and_then(|n| n.checked_mul(3)) != Some(img.px.len())
        || img.px.iter().any(|v| !v.is_finite())
    {
        return Err(invalid("image", "invalid_roi"));
    }
    for (path, mask) in [("alpha", Some(hole)), ("forbidden", forbidden)] {
        if mask.is_some_and(|m| {
            (m.w, m.h) != (img.w, img.h)
                || Some(m.a.len()) != pixels
                || m.a.iter().any(|a| !(0.0..=1.0).contains(a))
        }) {
            return Err(invalid(path, "invalid_roi_alpha"));
        }
    }
    let counts = [
        p.coarse_hole_r,
        p.em_iters_coarse,
        p.em_iters_fine,
        p.pm_iters,
        p.block,
    ];
    if p.patch as usize != PATCH || counts.contains(&0) || !(1.0..=10.0).contains(&p.gamma) {
        return Err(invalid("classic", "invalid_params"));
    }
    Ok(())
}

fn check_cancel(cancel: &dyn CancelToken) -> Result<(), HealError> {
    if cancel.is_cancelled() {
        return Err(HealError::Cancelled);
    }
    Ok(())
}

fn filled<T: Clone>(len: usize, value: T) -> Result<Vec<T>, HealError> {
    let mut data = Vec::new();
    data.try_reserve_exact(len).map_err(|_| HealError::Oom)?;
    data.resize(len, value);
    Ok(data)
}
