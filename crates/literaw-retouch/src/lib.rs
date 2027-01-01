//! `literaw-retouch` — Smoothing, dodge and burn, frequency separation, heal, liquify, guardrail metrics.
//!
//! Skeleton crate (SPEC-F00 T-F00-02). Real API lands in later specs.
#![forbid(unsafe_code)]

pub mod blemish;
pub mod features;
pub mod guard;
pub mod heal;
pub mod liquify;
pub mod skin;
pub mod tone;

/// Name of this crate; used by the skeleton doc test.
///
/// ```
/// assert_eq!(literaw_retouch::CRATE_NAME, "literaw-retouch");
/// ```
pub const CRATE_NAME: &str = "literaw-retouch";
