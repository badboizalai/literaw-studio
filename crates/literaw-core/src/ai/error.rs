//! AI errors and their wire codes (SPEC-F04 `error-codes.json`, `ipc-ai.md`).

use super::GateReason;

#[derive(Debug, thiserror::Error)]
pub enum AiError {
    #[error("model required")]
    ModelRequired { model_id: String, size_bytes: u64 },
    #[error("integrity")]
    Integrity { model_id: String },
    #[error("download")]
    Download { reason: String },
    #[error("offline")]
    Offline,
    #[error("gate {0:?}")]
    Gate(GateReason),
    #[error("provider unavailable: {0}")]
    ProviderUnavailable(String),
    #[error("vram")]
    Vram,
    #[error("unsupported op {0}")]
    UnsupportedOp(String),
    /// Internal: triggers the CPU fallback before it can reach the UI.
    #[error("non-finite output")]
    NonFinite,
    #[error("cancelled")]
    Cancelled,
    #[error("panic")]
    Panic,
    #[error("runtime: {0}")]
    Runtime(String),
    /// `models.lock.json` does not parse or breaks a schema rule.
    #[error("lock: {0}")]
    Lock(String),
}

impl AiError {
    /// Wire `ErrorCode`; the IPC layer turns it into `IpcError`.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::ModelRequired { .. } => "E_MODEL_REQUIRED",
            Self::Integrity { .. } | Self::Lock(_) => "E_MODEL_INTEGRITY",
            Self::Download { .. } => "E_MODEL_DOWNLOAD",
            Self::Offline => "E_NETWORK_OFF",
            Self::Cancelled => "E_CANCELLED",
            Self::Gate(_)
            | Self::ProviderUnavailable(_)
            | Self::Vram
            | Self::UnsupportedOp(_)
            | Self::NonFinite
            | Self::Panic
            | Self::Runtime(_) => "E_AI_FAILED",
        }
    }

    /// The `reason` parameter of `E_AI_FAILED` and `E_MODEL_DOWNLOAD`.
    #[must_use]
    pub fn reason(&self) -> Option<&str> {
        match self {
            Self::Download { reason } => Some(reason),
            Self::Gate(GateReason::Revoked) => Some("revoked"),
            Self::Gate(_) => Some("license_gate"),
            Self::ProviderUnavailable(_) => Some("provider"),
            Self::Vram => Some("vram"),
            Self::UnsupportedOp(_) => Some("unsupported_op"),
            Self::Panic => Some("panic"),
            Self::NonFinite | Self::Runtime(_) => Some("runtime"),
            Self::ModelRequired { .. }
            | Self::Integrity { .. }
            | Self::Lock(_)
            | Self::Offline
            | Self::Cancelled => None,
        }
    }
}
