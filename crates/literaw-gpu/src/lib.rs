//! `literaw-gpu` — wgpu context, buffer/texture pools, pass builder, WGSL shaders.
//!
//! Skeleton crate (SPEC-F00 T-F00-02). Real API lands in later specs.

// CHG-0076 (RISK-018): the filters behind this flag wait for Legal and must never ship.
#[cfg(all(not(debug_assertions), feature = "patent-review-filters"))]
compile_error!("`patent-review-filters` is for debug builds only (CHG-0076)");

/// Name of this crate; used by the skeleton doc test.
///
/// ```
/// assert_eq!(literaw_gpu::CRATE_NAME, "literaw-gpu");
/// ```
pub const CRATE_NAME: &str = "literaw-gpu";

pub mod adapters;
pub mod develop;
pub mod heal;
pub mod lut_cache;
pub mod megapass;
pub mod selftest;

/// Host GPU cho các node pipeline.
pub mod nodes {
    pub mod color_base;
    pub mod demosaic;
    pub mod detail;
    pub mod effects;
    pub mod geometry;
    pub mod highlight;
    pub mod local;
    pub mod mask;
    pub mod mask_refine;
    pub mod output;
    pub mod output_sharpen;
    pub mod presence;
    pub mod retouch_blemish;
    pub mod retouch_dark_circle;
    pub mod retouch_features;
    pub mod retouch_liquify;
    pub mod retouch_skin;
    pub mod retouch_tone;
    pub mod tone;
    pub mod tone_bilateral;
}
