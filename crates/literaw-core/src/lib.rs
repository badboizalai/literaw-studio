//! `literaw-core` — ParamStore, History, PipelineGraph, NodeCache, RenderScheduler, errors; backend traits.
//!
//! Skeleton crate (SPEC-F00 T-F00-02). Real API lands in later specs.
#![forbid(unsafe_code)]

pub mod error;
pub mod exec;
pub mod geom;
pub mod graph;
pub mod nodes;
pub mod ops;
pub mod optics;
pub mod params;
pub mod pyramid;
pub mod raw;

/// Name of this crate; used by the skeleton doc test.
///
/// ```
/// assert_eq!(literaw_core::CRATE_NAME, "literaw-core");
/// ```
pub const CRATE_NAME: &str = "literaw-core";
