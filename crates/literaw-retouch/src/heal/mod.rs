//! SPEC-M06 — Heal / Clone / Remove types and engine.
#![forbid(unsafe_code)]

pub mod clone;
#[cfg(feature = "patent-review-filters")]
pub mod inpaint_classic;
pub mod noise_match;
pub mod poisson;
pub mod source_pick;
pub mod types;

pub use types::*;

/// CPU [`HealEngine`] of M06, also used by SPEC-R02 on its N15 input (REQ-M06-18).
///
/// Not `Clone` on purpose: `Clone::clone` would make `engine.clone(..)` ambiguous.
#[derive(Debug, Default)]
pub struct CpuHealEngine;

impl HealEngine for CpuHealEngine {
    fn pick_source(
        &self,
        img: &RoiImage,
        p: &SourcePickParams<'_>,
        cancel: &dyn CancelToken,
    ) -> Result<[f32; 2], HealError> {
        source_pick::pick_source(img, p, cancel)
    }

    fn clone(
        &self,
        img: &RoiImage,
        alpha: &RoiAlpha,
        offset_px: [f32; 2],
    ) -> Result<RoiImage, HealError> {
        clone::clone(img, alpha, offset_px)
    }

    fn heal(
        &self,
        img: &RoiImage,
        alpha: &RoiAlpha,
        offset_px: [f32; 2],
        p: &PoissonParams,
        cancel: &dyn CancelToken,
    ) -> Result<RoiImage, HealError> {
        poisson::heal(img, alpha, offset_px, p, cancel).map(|(out, _)| out)
    }

    /// Fill, then match the noise of the surroundings (REQ-M06-08).
    #[cfg(feature = "patent-review-filters")]
    fn remove_classic(
        &self,
        img: &RoiImage,
        hole: &RoiAlpha,
        op_id: &str,
        p: &ClassicInpaintParams,
        cancel: &dyn CancelToken,
    ) -> Result<RoiImage, HealError> {
        let (filled, _) = inpaint_classic::remove_classic(img, hole, None, op_id, p, cancel)?;
        noise_match::match_noise(&filled, hole, op_id)
    }

    /// Classic Remove awaits patent review (CHG-0076): always `engine_unavailable` here.
    #[cfg(not(feature = "patent-review-filters"))]
    fn remove_classic(
        &self,
        _img: &RoiImage,
        _hole: &RoiAlpha,
        _op_id: &str,
        _p: &ClassicInpaintParams,
        _cancel: &dyn CancelToken,
    ) -> Result<RoiImage, HealError> {
        Err(HealError::InvalidArg {
            path: "engine".into(),
            reason: "engine_unavailable".into(),
            max: None,
        })
    }
}
