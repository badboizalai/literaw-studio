//! `literaw-gpu` — wgpu context, buffer/texture pools, pass builder, WGSL shaders.
//!
//! Skeleton crate (SPEC-F00 T-F00-02). Real API lands in later specs.

/// Name of this crate; used by the skeleton doc test.
///
/// ```
/// assert_eq!(literaw_gpu::CRATE_NAME, "literaw-gpu");
/// ```
pub const CRATE_NAME: &str = "literaw-gpu";

pub mod adapters;
pub mod lut_cache;
pub mod megapass;
pub mod selftest;

/// Host GPU cho các node pipeline.
pub mod nodes {
    pub mod color_base;
    pub mod demosaic;
    pub mod detail;
    pub mod geometry;
    pub mod highlight;
    pub mod mask;
    pub mod mask_refine;
    pub mod output;
    pub mod presence;
    pub mod tone;
}
