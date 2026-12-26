//! N10 CPU reference for dehaze, clarity, and texture (SPEC-P05 T-P05-16, T-P05-17).

use std::sync::Arc;

use literaw_color::oklab::OklabWork;
use rayon::prelude::*;

#[cfg(feature = "patent-review-filters")]
use super::{DehazeCache, dehaze};
use super::{PRESENCE_CONSTS_V1, PresenceResolved, SKIN_BAND_V1, clarity, texture};
use crate::graph::cache::{CacheEntry, CachePayload};
use crate::graph::exec_cpu::{ExecError, NodeExec, NodeInput};
use crate::graph::registry::NodeId;
use crate::nodes::tone::{apply_gain, log_lum};
use crate::ops::{pyramid::Plane, skin::weight_oklch};
use crate::params::DevelopParams;

/// Full-frame CPU executor for N10. The caller supplies the original image's long edge
/// before pyramid downsampling. Dehaze, clarity, and texture read their neighborhoods from the frame.
pub struct PresenceNode {
    long_edge_l0: u32,
    #[cfg(feature = "patent-review-filters")]
    dehaze_cache: Arc<DehazeCache>,
}

impl PresenceNode {
    #[must_use]
    pub fn new(long_edge_l0: u32) -> Self {
        Self {
            long_edge_l0,
            #[cfg(feature = "patent-review-filters")]
            dehaze_cache: Arc::new(DehazeCache::default()),
        }
    }

    #[cfg(feature = "patent-review-filters")]
    #[must_use]
    pub fn with_dehaze_cache(long_edge_l0: u32, dehaze_cache: Arc<DehazeCache>) -> Self {
        Self {
            long_edge_l0,
            dehaze_cache,
        }
    }

    #[cfg(feature = "patent-review-filters")]
    #[must_use]
    pub fn dehaze_cache(&self) -> &Arc<DehazeCache> {
        &self.dehaze_cache
    }
}

impl NodeExec for PresenceNode {
    fn id(&self) -> NodeId {
        NodeId("N10")
    }

    fn is_identity(&self, p: &DevelopParams) -> bool {
        PresenceResolved::from_params(&p.presence, &PRESENCE_CONSTS_V1).is_identity()
    }

    #[allow(clippy::cast_possible_truncation)] // the skin-band implementation takes f32
    #[allow(clippy::too_many_lines)]
    fn run_cpu(&self, p: &DevelopParams, input: NodeInput<'_>) -> Result<CacheEntry, ExecError> {
        let [entry] = input.inputs else {
            return Err(ExecError::Other("N10 needs exactly one input".into()));
        };
        let CachePayload::Cpu(src) = &entry.payload else {
            return Err(ExecError::Other("N10 needs f32 input".into()));
        };
        let (width, height) = (input.roi.w as usize, input.roi.h as usize);
        if width.checked_mul(height).and_then(|n| n.checked_mul(3)) != Some(src.len()) {
            return Err(ExecError::Other("N10 RGB buffer does not match ROI".into()));
        }

        let output = |rgb: Arc<[f32]>| {
            let bytes = size_of_val(rgb.as_ref()) as u64;
            CacheEntry::new(
                CachePayload::Cpu(rgb),
                bytes,
                self.id(),
                input.level,
                String::new(),
            )
        };
        let k = &PRESENCE_CONSTS_V1;
        let presence = PresenceResolved::from_params(&p.presence, k);
        if presence.is_identity() || src.is_empty() {
            return Ok(output(Arc::clone(src)));
        }
        if input.roi.x != 0 || input.roi.y != 0 {
            return Err(ExecError::Other("N10 CPU needs a full frame".into()));
        }
        let check_cancel = || {
            if input.cancel.is_cancelled() {
                Err(ExecError::Cancelled)
            } else {
                Ok(())
            }
        };
        check_cancel()?;

        let long_edge_px = f64::from(self.long_edge_l0) / 2.0_f64.powi(i32::from(input.level));

        // Order (plan §5): dehaze (linear RGB) → clarity (ℓ) → texture (ℓ).
        #[cfg(feature = "patent-review-filters")]
        let dehazed: Option<Vec<f32>> = if presence.dehaze == 0.0 {
            None
        } else {
            let input_hash = *blake3::hash(bytemuck::cast_slice(src)).as_bytes();
            let rho_px = dehaze::patch_radius_px(long_edge_px, k);
            let r_refine_px = dehaze::refine_radius_px(long_edge_px, k);
            let key = dehaze::dehaze_cache_key(&input_hash, input.level, rho_px, r_refine_px);
            let prepared = self.dehaze_cache.get_or_build(key, || {
                dehaze::prepare_dehaze(src, width, height, long_edge_px, input.level, k)
            });
            check_cancel()?;
            Some(dehaze::apply_dehaze(
                src,
                width,
                height,
                presence.dehaze,
                &prepared,
                k,
            ))
        };
        // CHG-0076: no dehaze in default builds until the luminance-percentile veil (T-P05-31).
        #[cfg(not(feature = "patent-review-filters"))]
        let dehazed: Option<Vec<f32>> = if presence.dehaze == 0.0 {
            None
        } else {
            return Err(ExecError::Other("N10 CPU dehaze is unavailable".into()));
        };

        if presence.k_clar == 0.0 && presence.k_tex == 0.0 {
            check_cancel()?;
            let rgb = dehazed.map_or_else(|| Arc::clone(src), Arc::from);
            return Ok(output(rgb));
        }

        let base_rgb: &[f32] = dehazed.as_deref().unwrap_or(src);
        let mut ell = Plane {
            w: width,
            h: height,
            data: base_rgb
                .par_chunks_exact(3)
                .map(|px| log_lum(finite_rgb(px)))
                .collect(),
        };

        // SkinBand uses the original N10 input for both sliders (plan §5.3).
        let skin: Option<Vec<f32>> =
            if presence.skin_protect && (presence.k_clar > 0.0 || presence.k_tex > 0.0) {
                let work = OklabWork::new().map_err(|e| ExecError::Other(e.to_string()))?;
                Some(
                    src.par_chunks_exact(3)
                        .map(|px| {
                            let [lightness, chroma, hue] =
                                work.lch_from_work(finite_rgb(px).map(f64::from));
                            weight_oklch(
                                lightness as f32,
                                chroma as f32,
                                hue.to_degrees() as f32,
                                &SKIN_BAND_V1,
                            )
                        })
                        .collect(),
                )
            } else {
                None
            };
        let gain_at = |gain: f32, i: usize| {
            if let Some(weights) = &skin
                && gain > 0.0
            {
                gain * (1.0 - k.skin_protect_factor * weights[i])
            } else {
                gain
            }
        };
        if presence.k_clar != 0.0 {
            check_cancel()?;
            clarity::apply(&mut ell, long_edge_px, |i| gain_at(presence.k_clar, i), k);
        }
        if presence.k_tex != 0.0 {
            check_cancel()?;
            texture::apply(&mut ell, long_edge_px, |i| gain_at(presence.k_tex, i), k);
        }

        check_cancel()?;
        let mut out = vec![0.0; base_rgb.len()];
        out.par_chunks_exact_mut(3)
            .zip(base_rgb.par_chunks_exact(3))
            .zip(&ell.data)
            .for_each(|((dst, px), &adjusted)| {
                let rgb = finite_rgb(px);
                let delta = (adjusted - log_lum(rgb)).clamp(-k.gain_clamp_log2, k.gain_clamp_log2);
                dst.copy_from_slice(&apply_gain(rgb, delta.exp2()));
            });
        check_cancel()?;
        Ok(output(Arc::from(out)))
    }
}

fn finite_rgb(px: &[f32]) -> [f32; 3] {
    [px[0], px[1], px[2]].map(|v| if v.is_finite() { v } else { 0.0 })
}
