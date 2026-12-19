//! Export: settings and validation (SPEC-P12). Encoders, metadata and naming land in later tasks.

pub mod settings;
pub mod size;
pub mod validate;

pub use settings::*;
pub use size::output_size;
pub use validate::{Violation, parse, validate};
