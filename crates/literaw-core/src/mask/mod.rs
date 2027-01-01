//! Mask engine (SPEC-M01). T-M01-02: codec nét `lrs1` + raster `zst1`.
//! T-M01-03: kết hợp thành phần, refine, feather (CPU tham chiếu).
//! T-M01-04: thành phần analytic và khung toạ độ O.
//! T-M01-05: raster nét cọ (dab) CPU.
//! T-M01-07: thành phần `ai` qua `MaskSource` + trạng thái pending/unavailable.

pub mod ai_ref;
pub mod analytic;
mod auto_mask;
pub mod cache;
pub mod combine;
pub mod coord;
pub(crate) mod eval;
pub mod feather;
pub mod refine;
pub mod stroke;
pub mod stroke_codec;
