//! Core error type. Mapped to `IpcError` in one place (literaw-app `ipc/error.rs`).
//! Decode variants are flat until `RawError` exists (T-P01-01).

#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("cancelled")]
    Cancelled,
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("gpu device lost")]
    GpuDeviceLost,
    #[error("unsupported camera {make} {model}")]
    DecodeUnsupportedCamera { make: String, model: String },
    #[error("corrupt raw file")]
    DecodeCorrupt,
    #[error("decode limit {limit} exceeded: {value}")]
    DecodeLimit { limit: String, value: f64 },
    #[error("schema: {0}")]
    Schema(String),
    #[error("{0}")]
    Other(String),
}
