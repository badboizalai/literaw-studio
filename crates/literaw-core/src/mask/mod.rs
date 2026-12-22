//! Mask engine (SPEC-M01). T-M01-02: codec nét `lrs1` + raster `zst1`.
//! T-M01-03: kết hợp thành phần, refine, feather (CPU tham chiếu).

pub mod combine;
pub mod feather;
pub mod refine;
pub mod stroke_codec;
