//! Why a license was not accepted.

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
        match self {
            Self::Format => "format",
            Self::Signature => "signature",
            Self::UnknownKey => "unknown_key",
            Self::NonCanonical => "non_canonical",
            Self::WrongMajor => "wrong_major",
            Self::Revoked => "revoked",
            Self::Storage => "storage",
        }
    }
}
