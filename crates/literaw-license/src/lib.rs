//! `literaw-license` — Ed25519 license verification and license model.
//!
//! SPEC-D04 `contracts/license_types.rs`. T-D04-01 only fixes the API the tests need;
//! parsing and verification land in T-D04-02.
#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};

/// Name of this crate; used by the skeleton doc test.
///
/// ```
/// assert_eq!(literaw_license::CRATE_NAME, "literaw-license");
/// ```
pub const CRATE_NAME: &str = "literaw-license";

/// License text `LRL1.<payload_b64url>.<sig_b64url>`, from `license.lic` or the clipboard.
#[derive(Debug)]
pub struct LicenseText {
    _text: String,
}

impl LicenseText {
    /// Drops surplus whitespace; `=` padding is not accepted.
    ///
    /// # Errors
    /// [`LicenseError::Format`] when the text is not a well-formed license.
    pub fn parse(_s: &str) -> Result<Self, LicenseError> {
        unimplemented!("T-D04-02")
    }
}

/// Signed payload (DEC-136: no name, no email, no hash of either).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Claims {
    pub v: u8,
    /// ULID.
    pub lid: String,
    pub kid: String,
    pub edition: Edition,
    pub features: Vec<Feature>,
    pub max_major: u16,
    pub seats: u8,
    /// `YYYY-MM-DD`.
    pub issued: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Edition {
    Personal,
    Studio,
    Beta,
    Edu,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Feature {
    Core,
    AiRetouch,
    Batch,
    PresetPack,
}

/// Public keys by `kid`.
#[derive(Debug)]
pub struct KeyRing {
    _private: (),
}

impl KeyRing {
    /// Issuer keys embedded at build time, plus `kt` with the `test-keys` feature.
    #[must_use]
    pub fn issuer_builtin() -> Self {
        unimplemented!("T-D04-02")
    }
}

/// Checks schema, canonical form, key, signature (`verify_strict`) and `max_major >= app_major`.
///
/// # Errors
/// The [`LicenseError`] of the first check that fails.
pub fn verify(
    _text: &LicenseText,
    _keys: &KeyRing,
    _app_major: u16,
) -> Result<Claims, LicenseError> {
    unimplemented!("T-D04-02")
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum LicenseError {
    #[error("format")]
    Format,
    #[error("signature")]
    Signature,
    #[error("unknown_key")]
    UnknownKey,
    #[error("non_canonical")]
    NonCanonical,
    #[error("wrong_major")]
    WrongMajor,
    #[error("revoked")]
    Revoked,
    #[error("storage")]
    Storage,
}

impl LicenseError {
    /// The `reason` in `IpcError.details` of `E_LICENSE_INVALID`.
    #[must_use]
    pub fn reason(&self) -> &'static str {
        unimplemented!("T-D04-02")
    }
}
