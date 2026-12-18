//! Core error type. Mapped to `IpcError` in one place (literaw-app `ipc/error.rs`).

use crate::raw::RawError;

#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("cancelled")]
    Cancelled,
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("gpu device lost")]
    GpuDeviceLost,
    #[error("raw decode: {0}")]
    Raw(#[from] RawError),
    #[error("schema: {0}")]
    Schema(String),
    #[error("{0}")]
    Other(String),
}
