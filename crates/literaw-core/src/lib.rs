//! `literaw-core` — ParamStore, History, PipelineGraph, NodeCache, RenderScheduler, errors; backend traits.
//!
//! Skeleton crate (SPEC-F00 T-F00-02). Real API lands in later specs.
// `deny` on Windows only: `memory::machine` calls DXGI and `GlobalMemoryStatusEx`.
#![cfg_attr(not(windows), forbid(unsafe_code))]
#![cfg_attr(windows, deny(unsafe_code))]

// CHG-0076 (RISK-018): the filters behind this flag wait for Legal and must never ship.
#[cfg(all(not(debug_assertions), feature = "patent-review-filters"))]
compile_error!("`patent-review-filters` is for debug builds only (CHG-0076)");

pub use literaw_ai::runtime as ai;
pub use literaw_retouch::guard;
pub mod analysis;
pub mod compare;
pub mod error;
pub mod exec;
pub mod export;
pub mod geom;
pub mod graph;
pub mod library;
pub mod mask;
pub mod memory;
pub mod nodes;
pub mod ops;
pub mod optics;
pub mod params;
pub mod pyramid;
pub mod raw;
pub mod settings;
pub mod stats;
pub mod tiles;
pub mod viewport;

/// Name of this crate; used by the skeleton doc test.
///
/// ```
/// assert_eq!(literaw_core::CRATE_NAME, "literaw-core");
/// ```
pub const CRATE_NAME: &str = "literaw-core";
