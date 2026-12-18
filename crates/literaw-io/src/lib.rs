//! `literaw-io` — Sidecar, migrations, SQLite cache, codecs, EXIF, settings.
//!
//! Skeleton crate (SPEC-F00 T-F00-02). Real API lands in later specs.
#![forbid(unsafe_code)]

pub mod sidecar;

/// Name of this crate; used by the skeleton doc test.
///
/// ```
/// assert_eq!(literaw_io::CRATE_NAME, "literaw-io");
/// ```
pub const CRATE_NAME: &str = "literaw-io";
