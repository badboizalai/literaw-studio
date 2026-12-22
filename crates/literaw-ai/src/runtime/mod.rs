//! AI runtime contracts (SPEC-M02): backend traits, `models.lock.json` types and
//! the license gate. Implementations live outside this module so tests can mock them.
#![forbid(unsafe_code)]

mod backend;
mod error;
mod gate;
mod lock;
mod tensor;

pub use backend::*;
pub use error::*;
pub use gate::*;
pub use lock::*;
pub use tensor::*;
