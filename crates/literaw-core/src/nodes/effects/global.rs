//! SPEC-L03 T-L03-07 — N16 shared L3 global pass preparation for glow/Orton and halation
//! (REQ-L03-11, REQ-L03-12, CHG-0097).

use std::sync::Arc;

use literaw_color::curvespace::perceptual_luma_inv;
use literaw_color::drt::DRT_V1;
use literaw_gpu::nodes::effects::{EffectsL3Source, EffectsLightStage};

use crate::graph::{CacheKey, ExecError, ExecRequest, NodeId};
use crate::params::{Effects, GlowMode};
use crate::pyramid::LinearImage;
use crate::tiles::global::{GlobalData, GlobalPasses};

use super::{cpu_ref, has_light_effects};

/// Registry ID of N16 Effects.
pub const N16: NodeId = NodeId("N16");
/// Pyramid level for the shared global light passes (1/8 resolution).
pub const GLOBAL_LEVEL: u8 = 3;
/// Fixed v1 halation perceptual threshold (Q7).
const HALATION_THRESHOLD: f32 = 0.80;
const L3_SCALE: f64 = 8.0;

/// Hashes only the N16 parameters that affect the prepared L3 light fields (glow and halation),
/// so grain/vignette edits reuse the cached global pass.
#[must_use]
pub fn light_params_digest(effects: &Effects) -> [u8; 32] {
    let mut h = blake3::Hasher::new();
    h.update(b"n16-light-params-v1");
    if effects.glow.amount != 0 {
        h.update(&[1]);
        h.update(&effects.glow.radius.to_le_bytes());
        h.update(&effects.glow.threshold.to_le_bytes());
        h.update(&[u8::from(matches!(effects.glow.mode, GlowMode::Orton))]);
    } else {
        h.update(&[0]);
    }
    if effects.halation.amount != 0 {
        h.update(&[1]);
        h.update(&effects.halation.radius.to_le_bytes());
    } else {
        h.update(&[0]);
    }
    *h.finalize().as_bytes()
}

/// Extra cache key bytes for N16 global passes: `D_V = max(W_V, H_V)` affecting σ.
#[must_use]
pub fn light_extra_key(view_size: (u32, u32)) -> [u8; 16] {
    let long_edge = view_size.0.max(view_size.1);
    let mut out = [0_u8; 16];
    out[..12].copy_from_slice(b"n16-glob-v1:");
    out[12..16].copy_from_slice(&long_edge.to_le_bytes());
    out
}

/// Prepares (or reuses from `passes`) N16's shared L3 glow and halation fields from the
/// full-frame N15 output at L3 (`n15_l3_image`). Returns `Ok(None)` when neither glow nor
/// halation is active.
///
/// # Errors
/// Returns [`ExecError`] if `n15_l3_image` is empty/mismatched on a cache miss or cancelled.
pub fn prepare_n16_light(
    passes: &mut GlobalPasses<LinearImage>,
    req: &ExecRequest<'_>,
    n15_l3_key: CacheKey,
    n15_l3_image: &LinearImage,
    view_size: (u32, u32),
) -> Result<Option<Arc<GlobalData<LinearImage>>>, ExecError> {
    prepare_n16_light_lazy(
        passes,
        req,
        n15_l3_key,
        (n15_l3_image.w, n15_l3_image.h),
        view_size,
        || Ok(n15_l3_image.clone()),
    )
}

/// Lazy variant of [`prepare_n16_light`] that only materialises the `LinearImage` on a cache
/// miss in `passes`.
///
/// # Errors
/// Returns [`ExecError`] if `build_l3` fails, returns an empty/mismatched image, or is cancelled.
pub fn prepare_n16_light_lazy(
    passes: &mut GlobalPasses<LinearImage>,
    req: &ExecRequest<'_>,
    n15_l3_key: CacheKey,
    l3_dims: (u32, u32),
    view_size: (u32, u32),
    build_l3: impl FnOnce() -> Result<LinearImage, ExecError>,
) -> Result<Option<Arc<GlobalData<LinearImage>>>, ExecError> {
    if !has_light_effects(&req.params.effects) {
        return Ok(None);
    }
    let digest = light_params_digest(&req.params.effects);
    let extra = light_extra_key(view_size);
    passes
        .compute_with_input(req, N16, n15_l3_key, l3_dims, Some(digest), &extra, || {
            let image = build_l3()?;
            let expected = (image.w as usize)
                .checked_mul(image.h as usize)
                .ok_or_else(|| ExecError::Other("N16 L3 dimensions overflow".into()))?;
            if (image.w, image.h) != l3_dims
                || image.data.is_empty()
                || image.data.len() != expected
            {
                return Err(ExecError::Other(
                    "N16 global pass needs a valid full-frame N15 L3 image".into(),
                ));
            }
            Ok((
                cpu_ref::prepare_light(&image, &req.params.effects, view_size),
                Vec::new(),
            ))
        })
        .map(Some)
}

/// Builds the GPU descriptor for the active L3 light passes.
#[must_use]
#[allow(clippy::cast_possible_truncation)]
pub(crate) fn gpu_light_stage(
    effects: &Effects,
    view_size: (u32, u32),
    key: [u8; 32],
    l3_source: EffectsL3Source,
) -> EffectsLightStage {
    let long_edge = f64::from(view_size.0.max(view_size.1));
    let glow_sigma_l3 = if effects.glow.amount != 0 {
        (long_edge * (0.002 + 0.05 * f64::from(effects.glow.radius) / 100.0) / L3_SCALE) as f32
    } else {
        0.0
    };
    let halation_sigma_l3 = if effects.halation.amount != 0 {
        (long_edge * (0.001 + 0.02 * f64::from(effects.halation.radius) / 100.0) / L3_SCALE) as f32
    } else {
        0.0
    };
    EffectsLightStage {
        key,
        l3_source,
        glow_sigma_l3,
        glow_threshold_y: perceptual_luma_inv(&DRT_V1, f32::from(effects.glow.threshold) / 100.0),
        glow_mode: u32::from(matches!(effects.glow.mode, GlowMode::Orton)),
        halation_sigma_l3,
        halation_threshold_y: perceptual_luma_inv(&DRT_V1, HALATION_THRESHOLD),
    }
}
