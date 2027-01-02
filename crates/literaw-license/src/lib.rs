//! `literaw-license` — Ed25519 license verification and license model.
//!
//! SPEC-D04 `contracts/license_types.rs`.
#![forbid(unsafe_code)]

mod error;
mod format;
mod jcs;
mod verify;

pub use error::LicenseError;
pub use format::{Claims, Edition, Feature, LicenseText};
pub use jcs::canonicalize;
pub use verify::{KeyRing, verify};

/// Name of this crate; used by the skeleton doc test.
///
/// ```
/// assert_eq!(literaw_license::CRATE_NAME, "literaw-license");
/// ```
pub const CRATE_NAME: &str = "literaw-license";
