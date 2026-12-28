//! Skin smoothing (SPEC-R01).

pub mod bands;
mod defaults;
pub mod gauss;
mod params;
pub mod stats;

pub use defaults::*;
pub(crate) use params::params_schema;
pub use params::*;
