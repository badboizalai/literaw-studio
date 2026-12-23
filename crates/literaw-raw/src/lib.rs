//! `literaw-raw` — Safe RAW decoding API over literaw-raw-sys.

pub mod cfa;
pub mod color;
pub mod decoder;
pub mod handle;
pub mod iptc;
pub mod limits;
pub mod meta;
pub mod orientation;
pub mod preview;
pub mod source;
pub mod xmp;

pub use cfa::{Cfa, copy_active};
pub use color::{ColorData, DngColor};
pub use decoder::{DecodeOptions, LibRawDecoder, RawDecoder, RawImage};
pub use meta::ImageMeta;
pub use preview::{EmbeddedPreview, embedded_preview};
pub use source::{
    DecodeLimits, FastHash, FileKind, RawError, RawSource, ReadStrategy, SourceInfo, fast_hash,
    normalize_windows_long_path, sniff,
};

/// Name of this crate; used by the skeleton doc test.
///
/// ```
/// assert_eq!(literaw_raw::CRATE_NAME, "literaw-raw");
/// ```
pub const CRATE_NAME: &str = "literaw-raw";
