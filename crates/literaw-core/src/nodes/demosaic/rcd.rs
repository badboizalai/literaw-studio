//! SPEC-P03 T-P03-07 — RCD (Ratio Corrected Demosaicing) Bayer CPU reference (REQ-P03-03, plan §3.2).
use super::normalize::NormMosaic;
use thiserror::Error;

/// Halo RCD (plan §3.2, REQ-P03-11).
pub const HALO_RCD: u32 = 8;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum RcdError {
    #[error("cfa is not a valid Bayer 2x2 pattern")]
    UnsupportedCfa,
    #[error("mosaic buffer too small: expected at least {expected}, got {got}")]
    BufferTooSmall { expected: usize, got: usize },
}

/// RCD CPU reference.
///
/// # Errors
/// Chưa cài đặt.
pub fn rcd_cpu(_m: &NormMosaic<'_>) -> Result<Vec<[f32; 3]>, RcdError> {
    Err(RcdError::UnsupportedCfa)
}
