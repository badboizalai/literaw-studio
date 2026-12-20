//! Export: settings, validation, sizes and file names (SPEC-P12). Encoders and metadata land in
//! later tasks.

pub mod encode;
pub mod metadata;
pub mod naming;
pub mod settings;
pub mod size;
pub mod validate;

pub use naming::{NameContext, NameGenerator, Resolution};
pub use settings::*;
pub use size::output_size;
pub use validate::{Violation, parse, validate};
