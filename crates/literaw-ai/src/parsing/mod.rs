//! SPEC-M04 — Face/skin parsing Track A: kiểu `MaskSet`/`MaskClass`, raster polygon SDF và Segmenter.
#![forbid(unsafe_code)]

mod polygon;
mod segmenter;
mod types;

pub use polygon::*;
pub use segmenter::*;
pub use types::*;
