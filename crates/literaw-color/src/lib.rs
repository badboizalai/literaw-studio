//! `literaw-color` — Colour matrices, ICC, DCP, LUT, delta-E, gamut mapping, film simulation.
//!
//! SPEC-P04 T-P04-01: primaries → matrices, Bradford CAT, xy↔XYZ, OETF/EOTF.
#![forbid(unsafe_code)]
// Small pure math helpers: errors are self-describing; published matrix/gamma literals stay verbatim.
#![allow(
    clippy::must_use_candidate,
    clippy::missing_errors_doc,
    clippy::unreadable_literal
)]

pub mod cat;
pub mod cct;
pub mod curvespace;
pub mod dcp;
pub mod dng;
pub mod drt;
pub mod gamut;
pub mod icc;
pub mod lrprofile;
pub mod lut;
pub mod measure;
pub mod oklab;
pub mod primaries;
pub mod skin;
pub mod transfer;

/// Errors from colour-math helpers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ColorError {
    /// Matrix is singular / non-finite.
    #[error("singular matrix")]
    SingularMatrix,
    /// Chromaticity or white point is degenerate (y = 0 or zero XYZ).
    #[error("invalid chromaticity")]
    InvalidChromaticity,
    /// No usable camera color matrix was provided.
    #[error("missing color matrix")]
    MissingColorMatrix,
    /// DCP profile failed validation or exceeded parser resource limits.
    #[error("dcp invalid: {0}")]
    DcpInvalid(&'static str),
    /// ICC profile unreadable or unsupported, or an invalid LUT request.
    #[error("icc invalid: {0}")]
    IccInvalid(&'static str),
    /// `.lrprofile.json` failed parsing or validation (field name or "json").
    #[error("profile invalid: {0}")]
    ProfileInvalid(&'static str),
}

/// Name of this crate; used by the skeleton doc test.
///
/// ```
/// assert_eq!(literaw_color::CRATE_NAME, "literaw-color");
/// ```
pub const CRATE_NAME: &str = "literaw-color";
