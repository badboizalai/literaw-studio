//! `literaw-license` — Ed25519 license verification and license model.
//!
//! SPEC-D04 `contracts/license_types.rs`.
#![forbid(unsafe_code)]

mod activation;
mod crl;
mod error;
mod format;
mod jcs;
mod verify;

pub use activation::{
    ActivationClaims, OfflineRequest, decode_offline_response, encode_offline_response,
    machine_hash, verify_token,
};
pub use crl::{Crl, verify_crl};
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
