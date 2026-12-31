//! CPU reference for `lip_color` (REQ-R04-10, -11; `feature-color-math.md` §3.6, §3.7, §4).
#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]

use literaw_ai::parsing::smoothstep;
use literaw_color::oklab::OklabWork;

use super::{
    CapHit, FeatureError, FeatureSkip, FeatureStats, LipColorParams, caps,
    gamut::gamut_map_chroma_work,
};
use crate::skin::gauss::normalized_gaussian;

/// Lightness lift of a full gloss highlight (§3.6).
const GLOSS_L_GAIN: f32 = 0.08;
/// Chroma reduction of a full gloss highlight (§3.6).
const GLOSS_C_CUT: f32 = 0.5;

/// Borrowed masks for one `lip_color` mouth ROI. An empty plane means "not available".
#[derive(Debug, Clone, Copy)]
pub struct LipInput<'a> {
    /// ROI width in pixels.
    pub width: u32,
    /// ROI height in pixels.
    pub height: u32,
    /// Lip alpha mask `lip_upper ∪ lip_lower` (`[0, 1]`).
    pub lips: &'a [f32],
    /// Filled `lips_outer` polygon from SPEC-M03 (`[0, 1]`, not yet dilated).
    pub lips_outer: &'a [f32],
}

/// Output metadata from one `lip_color` pass.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LipApplyReport {
    /// Why the layer was not applied; the pixels are then untouched.
    pub skipped: Option<FeatureSkip>,
    /// Per-[`CapHit`] pixel counts (non-zero entries only).
    pub cap_hits: Vec<(CapHit, u32)>,
}

/// Reusable CPU reference evaluator for `lip_color`.
pub struct LipColorer {
    oklab: OklabWork,
}

impl LipColorer {
    /// Builds the P04 color transform (`OklabWork`).
    ///
    /// # Errors
    /// Returns [`FeatureError`] if the P04 color matrices cannot be constructed.
    pub fn new() -> Result<Self, FeatureError> {
        let oklab = OklabWork::new().map_err(|e| FeatureError::Gpu(e.to_string()))?;
        Ok(Self { oklab })
    }

    /// Applies `lip_color` in place on the Oklab mouth ROI (`[L, a, b]` per pixel).
    ///
    /// The highlight term reads a neighbourhood of `0.1 · IOD`, so pass the whole mouth ROI or a
    /// tile with that halo. `opacity` is normalized in `0.0..=1.0`. Pixels with `w · |Δ| == 0` keep
    /// their exact input bits.
    ///
    /// # Errors
    /// Returns [`FeatureError`] on mismatched plane dimensions.
    // `float_cmp`: only a delta that changes nothing may keep the input bits.
    #[allow(clippy::float_cmp)]
    pub fn apply(
        &self,
        stats: &FeatureStats,
        oklab_pixels: &mut [[f32; 3]],
        input: &LipInput<'_>,
        params: LipColorParams,
        opacity: f32,
    ) -> Result<LipApplyReport, FeatureError> {
        let (width, height) = (input.width as usize, input.height as usize);
        let len = width
            .checked_mul(height)
            .ok_or_else(|| FeatureError::Gpu("lip ROI dimensions overflow".into()))?;
        let plane_ok = |plane: &[f32]| plane.is_empty() || plane.len() == len;
        if oklab_pixels.len() != len || !plane_ok(input.lips) || !plane_ok(input.lips_outer) {
            return Err(FeatureError::Gpu(
                "lip_color plane lengths do not match dimensions".into(),
            ));
        }
        let Some(lip_stats) = stats
            .lips
            .filter(|_| !input.lips.is_empty() && !input.lips_outer.is_empty())
        else {
            return Ok(LipApplyReport {
                skipped: Some(FeatureSkip::AiLowConfidence),
                cap_hits: Vec::new(),
            });
        };
        let opacity = opacity.clamp(0.0, 1.0);
        if opacity == 0.0 || (params.saturation == 0 && params.hue == 0 && params.gloss == 0) {
            return Ok(LipApplyReport::default());
        }

        let iod = stats.iod_px.max(0.0);
        let chroma = 1.0 + caps::LIP_C_GAIN * f32::from(params.saturation) / 100.0;
        let (sin, cos) = (caps::LIP_HUE_MAX_DEG * f32::from(params.hue) / 100.0)
            .to_radians()
            .sin_cos();
        let gloss = f32::from(params.gloss) / 100.0;
        // Highlight weight `H` is relative to the local lip lightness before any change.
        let l_plane: Vec<f32> = oklab_pixels.iter().map(|p| p[0]).collect();
        let l_local = if gloss > 0.0 && iod > 0.0 {
            normalized_gaussian(&l_plane, input.lips, input.width, input.height, 0.1 * iod)
        } else {
            l_plane
        };
        let h_edge = (2.0 * lip_stats.sigma_d).max(1e-5);
        let reach = disk(0.01 * iod);

        let mut gamut_hits = 0_u32;
        for (i, px) in oklab_pixels.iter_mut().enumerate() {
            let w = input.lips[i].clamp(0.0, 1.0) * opacity;
            if w <= 0.0 || !near(input.lips_outer, width, height, i, &reach) {
                continue;
            }
            let [l, a, b] = *px;
            let shine = gloss * smoothstep(0.0, h_edge, l - l_local[i]);
            let scale = chroma * (1.0 - GLOSS_C_CUT * shine);
            let dl = GLOSS_L_GAIN * shine * (1.0 - l).max(0.0);
            if dl == 0.0 && scale == 1.0 && params.hue == 0 {
                continue;
            }
            let a2 = scale * (a * cos - b * sin);
            let b2 = scale * (a * sin + b * cos);
            let out = [l + w * dl, a + w * (a2 - a), b + w * (b2 - b)];
            if out != *px {
                let (mapped, hit) = gamut_map_chroma_work(&self.oklab, out);
                *px = mapped;
                gamut_hits += u32::from(hit);
            }
        }

        Ok(LipApplyReport {
            skipped: None,
            cap_hits: (gamut_hits > 0)
                .then_some((CapHit::Gamut, gamut_hits))
                .into_iter()
                .collect(),
        })
    }
}

/// Integer offsets within Euclidean distance `radius`.
fn disk(radius: f32) -> Vec<(isize, isize)> {
    let r = radius.floor() as isize;
    let limit = (radius * radius) as isize;
    (-r..=r)
        .flat_map(|dy| (-r..=r).map(move |dx| (dx, dy)))
        .filter(|&(dx, dy)| dx * dx + dy * dy <= limit)
        .collect()
}

/// Whether pixel `i` lies in `mask ≥ 0.5` dilated by the `reach` offsets.
// shortcut: O(pixels × disk); fine for the ≤ 512 px ROI, use a distance transform if it grows.
fn near(mask: &[f32], width: usize, height: usize, i: usize, reach: &[(isize, isize)]) -> bool {
    let (x, y) = (i % width, i / width);
    reach.iter().any(
        |&(dx, dy)| match (x.checked_add_signed(dx), y.checked_add_signed(dy)) {
            (Some(nx), Some(ny)) => nx < width && ny < height && mask[ny * width + nx] >= 0.5,
            _ => false,
        },
    )
}
