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
