//! RAW decode types independent of FFI (SPEC-P01 contracts/raw_types.rs). T-P01-01 adds only the
//! error side; the `RawDecoder` trait and image types land in later P01 tasks.

pub use literaw_raw::{
    DecodeLimits, RawSource, fast_hash_file, meta::metadata as read_raw_metadata,
};

/// Detected by magic bytes, never by extension (TC-INT-RAW-017).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    TiffBasedRaw,
    Raf,
    Cr3,
    Orf,
    Rw2,
    Dng,
    Jpeg,
    Png,
    Heif,
    Webp,
    Tiff,
    Unknown,
}

/// Controlled decode failure (REQ-P01-08). Never panics across FFI.
#[derive(Debug, thiserror::Error)]
pub enum RawError {
    #[error("not found")]
    NotFound,
    #[error("permission denied")]
    Permission,
    #[error("io: {kind:?}")]
    Io { kind: std::io::ErrorKind },
    #[error("not a raw file ({detected:?})")]
    NotRaw { detected: FileKind },
    #[error("unsupported: {make} {model} ({reason})")]
    Unsupported {
        make: String,
        model: String,
        reason: &'static str,
    },
    #[error("corrupt: {reason}")]
    Corrupt { reason: &'static str, partial: bool },
    #[error("truncated")]
    Truncated,
    /// `kind`: pixels|edge|memory|file|time|meta
    #[error("limit: {kind}")]
    Limit { kind: &'static str },
    #[error("out of memory")]
    Oom,
    #[error("cancelled")]
    Cancelled,
    #[error("libraw internal code {code}")]
    Internal { code: i32 },
}
