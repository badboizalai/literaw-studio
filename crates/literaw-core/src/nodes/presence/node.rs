//! N10 CPU reference for dehaze, clarity, and texture (SPEC-P05 T-P05-16, T-P05-17).

use std::sync::Arc;

use literaw_color::oklab::OklabWork;
use rayon::prelude::*;
use tokio_util::sync::CancellationToken;

use super::{
    DehazeCache, DehazePrepared, PRESENCE_CONSTS_V1, PresenceResolved, SKIN_BAND_V1, clarity,
    dehaze, texture,
};
use crate::graph::cache::{CacheEntry, CachePayload, Roi};
use crate::graph::exec_cpu::{ExecError, NodeExec, NodeInput};
use crate::graph::registry::NodeId;
use crate::nodes::tone::{apply_gain, log_lum};
use crate::ops::{pyramid::Plane, skin::weight_oklch};
use crate::params::DevelopParams;

/// Full-image analysis used by N10 tiles at their original position in the rendered level.
pub(crate) struct PresencePrepared {
    haze: Option<Arc<DehazePrepared>>,
    clarity: Option<clarity::ClarityBase>,
}

impl PresencePrepared {
    pub(crate) fn with_haze(haze: Arc<DehazePrepared>) -> Self {
        Self {
            haze: Some(haze),
            clarity: None,
        }
    }
}

/// CPU executor for N10. The caller supplies the original image's long edge
/// before pyramid downsampling.
pub struct PresenceNode {
    long_edge_l0: u32,
    dehaze_cache: Arc<DehazeCache>,
}

impl PresenceNode {
    #[must_use]
    pub fn new(long_edge_l0: u32) -> Self {
        Self {
            long_edge_l0,
            dehaze_cache: Arc::new(DehazeCache::default()),
        }
    }

    #[must_use]
    pub fn with_dehaze_cache(long_edge_l0: u32, dehaze_cache: Arc<DehazeCache>) -> Self {
        Self {
            long_edge_l0,
            dehaze_cache,
        }
    }

    #[must_use]
    pub fn dehaze_cache(&self) -> &Arc<DehazeCache> {
        &self.dehaze_cache
    }

    pub(crate) fn texture_halo(&self, p: &DevelopParams) -> u32 {
        if p.presence.texture == 0 {
            return 0;
        }
        texture::halo(self.long_edge_px(0), &PRESENCE_CONSTS_V1)
    }

    fn long_edge_px(&self, level: u8) -> f64 {
        f64::from(self.long_edge_l0) / 2.0_f64.powi(i32::from(level))
    }

    fn prepare_haze(&self, src: &[f32], roi: Roi, level: u8) -> Arc<DehazePrepared> {
        let k = &PRESENCE_CONSTS_V1;
        let long_edge_px = self.long_edge_px(level);
        let mut hash = blake3::Hasher::new();
        hash.update(&roi.w.to_le_bytes());
        hash.update(&roi.h.to_le_bytes());
        hash.update(bytemuck::cast_slice(src));
        let input_hash = *hash.finalize().as_bytes();
        let rho_px = dehaze::patch_radius_px(long_edge_px, k);
        let r_refine_px = dehaze::refine_radius_px(long_edge_px, k);
        let key = dehaze::dehaze_cache_key(&input_hash, level, rho_px, r_refine_px);
        self.dehaze_cache.get_or_build(key, || {
            dehaze::prepare_dehaze(src, roi.w as usize, roi.h as usize, long_edge_px, level, k)
        })
    }

    #[cfg(not(feature = "patent-review-filters"))]
    pub(crate) fn prepare_analysis_haze(
        &self,
        src: &[f32],
        roi: Roi,
        analysis_level: u8,
        render_level: u8,
    ) -> Arc<DehazePrepared> {
        dehaze::rescale_veil(
            self.prepare_haze(src, roi, analysis_level),
            analysis_level,
            render_level,
        )
    }

    pub(crate) fn prepare(
        &self,
        p: &DevelopParams,
        src: &[f32],
        roi: Roi,
        level: u8,
        cancel: &CancellationToken,
        mut haze: Option<Arc<DehazePrepared>>,
    ) -> Result<PresencePrepared, ExecError> {
        check_cancel(cancel)?;
        let k = &PRESENCE_CONSTS_V1;
        let resolved = PresenceResolved::from_params(&p.presence, k);
        if resolved.dehaze != 0.0 && haze.is_none() {
            haze = Some(self.prepare_haze(src, roi, level));
        }
        let clarity = if resolved.k_clar == 0.0 {
            None
        } else {
            check_cancel(cancel)?;
            let dehazed = haze
                .as_ref()
                .map(|prepared| apply_dehaze(src, roi, resolved.dehaze, prepared));
            let ell = log_luminance(dehazed.as_deref().unwrap_or(src), roi);
            Some(clarity::prepare(&ell, self.long_edge_px(level), k, cancel)?)
        };
        check_cancel(cancel)?;
        Ok(PresencePrepared { haze, clarity })
    }

    #[allow(clippy::cast_possible_truncation)] // the skin-band implementation takes f32
    #[allow(clippy::too_many_lines)]
    pub(crate) fn run_prepared(
        &self,
        p: &DevelopParams,
        input: &NodeInput<'_>,
        prepared: Option<&PresencePrepared>,
        is_tile: bool,
    ) -> Result<CacheEntry, ExecError> {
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
        check_cancel(input.cancel)?;
        let long_edge_px = self.long_edge_px(input.level);

        // Order (plan §5): dehaze (linear RGB) → clarity (ℓ) → texture (ℓ).
        let dehazed = if presence.dehaze == 0.0 {
            None
        } else {
            let owned;
            let haze = match prepared.and_then(|prep| prep.haze.as_deref()) {
                Some(haze) => haze,
                None if !is_tile => {
                    owned = self.prepare_haze(src, input.roi, input.level);
                    &owned
                }
                None => return Err(ExecError::Other("N10 tile needs dehaze preparation".into())),
            };
            check_cancel(input.cancel)?;
            Some(apply_dehaze(src, input.roi, presence.dehaze, haze))
        };

        if presence.k_clar == 0.0 && presence.k_tex == 0.0 {
            check_cancel(input.cancel)?;
            let rgb = dehazed.map_or_else(|| Arc::clone(src), Arc::from);
            return Ok(output(rgb));
        }

        let base_rgb: &[f32] = dehazed.as_deref().unwrap_or(src);
        let mut ell = log_luminance(base_rgb, input.roi);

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
            check_cancel(input.cancel)?;
            let owned;
            let base = match prepared.and_then(|prep| prep.clarity.as_ref()) {
                Some(base) => base,
                None if !is_tile => {
                    owned = clarity::prepare(&ell, long_edge_px, k, input.cancel)?;
                    &owned
                }
                None => {
                    return Err(ExecError::Other(
                        "N10 tile needs clarity preparation".into(),
                    ));
                }
            };
            clarity::apply(
                &mut ell,
                input.roi,
                base,
                |i| gain_at(presence.k_clar, i),
                k,
            );
        }
        if presence.k_tex != 0.0 {
            check_cancel(input.cancel)?;
            texture::apply(&mut ell, long_edge_px, |i| gain_at(presence.k_tex, i), k);
        }

        check_cancel(input.cancel)?;
        let mut out = vec![0.0; base_rgb.len()];
        out.par_chunks_exact_mut(3)
            .zip(base_rgb.par_chunks_exact(3))
            .zip(&ell.data)
            .for_each(|((dst, px), &adjusted)| {
                let rgb = finite_rgb(px);
                let delta = (adjusted - log_lum(rgb)).clamp(-k.gain_clamp_log2, k.gain_clamp_log2);
                dst.copy_from_slice(&apply_gain(rgb, delta.exp2()));
            });
        check_cancel(input.cancel)?;
        Ok(output(Arc::from(out)))
    }
}

impl NodeExec for PresenceNode {
    fn id(&self) -> NodeId {
        NodeId("N10")
    }

    fn is_identity(&self, p: &DevelopParams) -> bool {
        PresenceResolved::from_params(&p.presence, &PRESENCE_CONSTS_V1).is_identity()
    }

    fn run_cpu(&self, p: &DevelopParams, input: NodeInput<'_>) -> Result<CacheEntry, ExecError> {
        let is_tile = input.roi.x != 0 || input.roi.y != 0;
        self.run_prepared(p, &input, None, is_tile)
    }
}

fn check_cancel(cancel: &CancellationToken) -> Result<(), ExecError> {
    if cancel.is_cancelled() {
        Err(ExecError::Cancelled)
    } else {
        Ok(())
    }
}

fn log_luminance(rgb: &[f32], roi: Roi) -> Plane {
    Plane {
        w: roi.w as usize,
        h: roi.h as usize,
        data: rgb
            .par_chunks_exact(3)
            .map(|px| log_lum(finite_rgb(px)))
            .collect(),
    }
}

fn apply_dehaze(src: &[f32], roi: Roi, amount: f32, haze: &DehazePrepared) -> Vec<f32> {
    dehaze::apply_dehaze_at(
        src,
        [roi.w as usize, roi.h as usize],
        [roi.x as usize, roi.y as usize],
        amount,
        haze,
        &PRESENCE_CONSTS_V1,
    )
}

fn finite_rgb(px: &[f32]) -> [f32; 3] {
    [px[0], px[1], px[2]].map(|v| if v.is_finite() { v } else { 0.0 })
}
