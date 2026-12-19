//! SPEC-F03 spike harness: shared MediaPipe pre/post-processing, backend abstraction and statistics.
//! Throwaway code (branch `spike/f03-ai-runtime`, never merged to `main`).
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    clippy::similar_names,
    clippy::many_single_char_names,
    clippy::too_many_lines,
    clippy::missing_errors_doc,
    clippy::must_use_candidate
)]

pub mod backend;
pub mod bench;
pub mod mp;
pub mod schema;
pub mod stats;
pub mod sysinfo;

/// Errors of the spike runtime layer (shape follows `contracts/inference-backend.md` `AiError`).
#[derive(thiserror::Error, Debug)]
pub enum AiError {
    #[error("provider unavailable: {0}")]
    ProviderUnavailable(String),
    #[error("unsupported op: {0}")]
    UnsupportedOp(String),
    #[error("model integrity: {0}")]
    Integrity(String),
    #[error("non-finite output")]
    NonFinite,
    #[error("runtime: {0}")]
    Runtime(String),
}

/// O2 WinML probe placeholder (feature `winml`, Windows only). Not implemented: see `WINML_NOTES.md` for the
/// researched call paths and the test plan. Returns an explicit error so the harness reports "not concluded".
#[cfg(feature = "winml")]
pub fn winml_probe() -> Result<(), AiError> {
    Err(AiError::ProviderUnavailable(
        "WinML probe not implemented in this spike session (see WINML_NOTES.md)".into(),
    ))
}
