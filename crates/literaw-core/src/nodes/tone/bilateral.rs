//! N08 CPU full-image bilateral-grid cache and tile application (CHG-0076).
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};

use rayon::prelude::*;
use tokio_util::sync::CancellationToken;

use super::{
    ToneConsts, ToneMethodResolved, ToneResolved, apply_gain, coef_grid_key, log_lum, tone_gain,
};
use crate::graph::cache::{CacheKey, Roi};
use crate::graph::exec_cpu::ExecError;
use crate::ops::bilateral_grid::{BilateralGrid, BilateralGridConsts};

struct BilateralToneConsts;

impl BilateralToneConsts {
    const RADIUS_REL: f32 = 0.015;
    const MIN_STEP: u32 = 2;
    const CACHE_CAPACITY: usize = 4;
    // Rescale only if computing Y / GREY would overflow f32.
    const OVERFLOW_EV: f32 = 3.0;
}

#[derive(Default)]
pub(super) struct BilateralCache(Mutex<VecDeque<(CacheKey, Arc<BilateralGrid>)>>);

impl BilateralCache {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub(super) fn prepare(
        &self,
        rgb: &[f32],
        size: [u32; 2],
        level: u8,
        cancel: &CancellationToken,
    ) -> Result<Arc<BilateralGrid>, ExecError> {
        let [w, h] = size;
        validate_rgb(rgb, w, h)?;
        if cancel.is_cancelled() {
            return Err(ExecError::Cancelled);
        }

        // A grid step is half the filter radius at this level.
        let radius = f64::from(BilateralToneConsts::RADIUS_REL) * f64::from(w.max(h));
        let step = ((radius / 2.0).ceil() as u32).max(BilateralToneConsts::MIN_STEP);
        let mut hash = blake3::Hasher::new();
        hash.update(&w.to_le_bytes());
        hash.update(&h.to_le_bytes());
        hash.update(bytemuck::cast_slice(rgb));
        let key = coef_grid_key(
            hash.finalize().as_bytes(),
            level,
            BilateralToneConsts::RADIUS_REL,
            BilateralGridConsts::RANGE_STEP,
            step,
            ToneMethodResolved::BilateralGrid,
        );

        // Serialize misses so concurrent callers for a frame build exactly one grid.
        let mut cache = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if cancel.is_cancelled() {
            return Err(ExecError::Cancelled);
        }
        if let Some((_, grid)) = cache.iter().find(|(cached, _)| *cached == key) {
            return Ok(Arc::clone(grid));
        }
        let grid = Arc::new(BilateralGrid::build(
            size,
            step,
            |x, y| {
                let i = (y as usize * w as usize + x as usize) * 3;
                pixel_log_lum(finite_rgb(&rgb[i..i + 3]))
            },
            cancel,
        )?);
        if cache.len() == BilateralToneConsts::CACHE_CAPACITY {
            cache.pop_front();
        }
        cache.push_back((key, Arc::clone(&grid)));
        Ok(grid)
    }
}

pub(super) fn validate_rgb(rgb: &[f32], w: u32, h: u32) -> Result<(), ExecError> {
    let expected = (w as usize)
        .checked_mul(h as usize)
        .and_then(|n| n.checked_mul(3));
    if expected == Some(rgb.len()) {
        Ok(())
    } else {
        Err(ExecError::Other(format!(
            "N08 RGB length {} does not match {w}x{h}",
            rgb.len()
        )))
    }
}

fn finite_rgb(pixel: &[f32]) -> [f32; 3] {
    [pixel[0], pixel[1], pixel[2]].map(|c| if c.is_finite() { c } else { 0.0 })
}

fn pixel_log_lum(rgb: [f32; 3]) -> f32 {
    let luma = log_lum(rgb);
    if luma.is_finite() {
        luma
    } else {
        let ev = BilateralToneConsts::OVERFLOW_EV;
        log_lum(rgb.map(|v| v / ev.exp2())) + ev
    }
}

pub(super) fn apply_tile(
    src: &[f32],
    roi: Roi,
    grid: Option<&BilateralGrid>,
    tone: &ToneResolved,
    consts: &ToneConsts,
    cancel: &CancellationToken,
) -> Result<Vec<f32>, ExecError> {
    if cancel.is_cancelled() {
        return Err(ExecError::Cancelled);
    }
    if tone.is_identity() {
        return Ok(src.to_vec());
    }

    let mut out = vec![0.0; src.len()];
    let row_len = (roi.w as usize * 3).max(1);
    let grid = grid.filter(|_| tone.a_h != 0.0 || tone.a_s != 0.0);
    out.par_chunks_mut(row_len)
        .zip(src.par_chunks(row_len))
        .zip(roi.y..roi.y + roi.h)
        .try_for_each(|((dst, row), y)| {
            if cancel.is_cancelled() {
                return Err(ExecError::Cancelled);
            }
            for ((dst, px), x) in dst
                .chunks_exact_mut(3)
                .zip(row.chunks_exact(3))
                .zip(roi.x..roi.x + roi.w)
            {
                let rgb = finite_rgb(px);
                let luma = pixel_log_lum(rgb);
                let base = grid.map_or(luma, |g| g.slice(x, y, luma));
                let gain = tone_gain(luma, tone.map_log_lum(luma, base, consts), consts);
                let mut mapped = apply_gain(rgb, gain);
                if mapped.iter().any(|v| !v.is_finite()) {
                    // Limit the same gain for all channels if it would exceed f32's range.
                    let peak = rgb[0].abs().max(rgb[1].abs()).max(rgb[2].abs());
                    mapped = apply_gain(rgb, (f32::MAX / peak).next_down());
                }
                dst.copy_from_slice(&mapped);
            }
            Ok(())
        })?;
    Ok(out)
}
