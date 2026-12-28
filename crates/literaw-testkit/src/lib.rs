//! `literaw-testkit` — Test helpers: golden compare (delta-E, SSIM), fixtures loader, WARP adapter.
//!
//! Skeleton crate (SPEC-F00 T-F00-02). Real API lands in later specs.
#![forbid(unsafe_code)]

pub mod demosaic_metrics;
pub mod golden;
pub mod mosaic_synth;
pub mod skin_shift;
pub mod syn_tone;
pub mod tone_metrics;

/// Name of this crate; used by the skeleton doc test.
///
/// ```
/// assert_eq!(literaw_testkit::CRATE_NAME, "literaw-testkit");
/// ```
pub const CRATE_NAME: &str = "literaw-testkit";
