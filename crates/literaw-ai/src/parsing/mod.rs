//! SPEC-M04 — Face/skin parsing Track A: kiểu `MaskSet`/`MaskClass`, raster polygon SDF,
//! Multiclass + hợp nhất xác suất và Segmenter.
#![forbid(unsafe_code)]

mod format;
mod fuse;
mod multiclass;
mod polygon;
mod segmenter;
mod types;

pub use fuse::*;
pub use multiclass::*;
pub use polygon::*;
pub use segmenter::*;
pub use types::*;
