//! Toán tử ảnh CPU dùng chung giữa các node (SPEC-P05).
pub mod bilateral_grid;
#[cfg(feature = "patent-review-filters")]
pub mod guided;
pub mod minfilter;
pub mod pyramid;
pub mod skin;
pub mod vibsat;
