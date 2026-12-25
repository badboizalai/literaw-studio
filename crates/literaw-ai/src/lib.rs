//! `literaw-ai` — ONNX Runtime wrapper, model registry, downloader, VRAM budgeter.
//!
//! Skeleton crate (SPEC-F00 T-F00-02). Real API lands in later specs.

/// Name of this crate; used by the skeleton doc test.
///
/// ```
/// assert_eq!(literaw_ai::CRATE_NAME, "literaw-ai");
/// ```
pub const CRATE_NAME: &str = "literaw-ai";

pub mod backend;
pub mod cache;
pub mod download;
pub mod face;
#[cfg(any(test, feature = "fault-injection"))]
pub mod fault;
pub mod parsing;
pub mod pool;
pub mod provider;
pub mod registry;
pub mod runtime;
pub mod service;
