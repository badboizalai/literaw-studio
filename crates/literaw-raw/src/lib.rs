//! `literaw-raw` — Safe RAW decoding API over literaw-raw-sys.

pub mod cfa;
pub mod color;
pub mod decoder;
pub mod handle;
pub mod hash;
pub mod iptc;
pub mod limits;
pub mod meta;
pub mod orientation;
pub mod preview;
#[cfg(feature = "rawler")]
pub mod rawler_ab;
pub mod source;
pub mod xmp;

pub use cfa::{Cfa, copy_active};
pub use color::{ColorData, DngColor};
pub use decoder::{DecodeOptions, LibRawDecoder, RawDecoder, RawImage};
pub use hash::{FastHash, fast_hash, fast_hash_file};
pub use meta::ImageMeta;
pub use preview::{EmbeddedPreview, embedded_preview};
pub use source::{
    DecodeLimits, FileKind, RawError, RawSource, ReadStrategy, SourceInfo,
    normalize_windows_long_path, sniff,
};

/// `decode{format, ms, mp}` span (REQ-P01-17, SPEC-F06). Never includes paths or personal metadata.
#[must_use]
pub(crate) fn decode_span(format: &str) -> tracing::Span {
    tracing::debug_span!(
        "decode",
        format,
        ms = tracing::field::Empty,
        mp = tracing::field::Empty
    )
}

/// Name of this crate; used by the skeleton doc test.
///
/// ```
/// assert_eq!(literaw_raw::CRATE_NAME, "literaw-raw");
/// ```
pub const CRATE_NAME: &str = "literaw-raw";
