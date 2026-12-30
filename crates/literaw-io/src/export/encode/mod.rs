//! Encoders (SPEC-P12): the atomic output file, the row-sink contract, JPEG, TIFF and PNG.

use std::io;
use std::path::{Path, PathBuf};

pub use literaw_core::export::{RowInfo, RowSink, SinkErr};

use super::metadata::EncodedMetadata;
use super::settings::ExportSettings;

pub mod atomic;
#[cfg(feature = "export-avif")]
pub mod avif;
mod icc_app2;
pub mod jpeg;
pub mod png;
pub mod tiff;

fn sink_io(e: &io::Error) -> SinkErr {
    match e.kind() {
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => SinkErr::Disk,
        io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => SinkErr::Permission,
        // The kind only: the message of an OS error may carry a path (DEC-025).
        kind => SinkErr::Io(kind.to_string()),
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ExportError {
    #[error("invalid settings")]
    Invalid(Vec<String>),
    #[error("disk full")]
    Disk,
    #[error("permission")]
    Permission,
    #[error("cancelled")]
    Cancelled,
    #[error("encode: {0}")]
    Encode(String),
    #[error("render")]
    Render,
}

impl From<io::Error> for ExportError {
    fn from(e: io::Error) -> Self {
        match e.kind() {
            io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => Self::Disk,
            io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => Self::Permission,
            // The kind only: the message of an OS error may carry a path (DEC-025).
            kind => Self::Encode(kind.to_string()),
        }
    }
}

/// A [`RowSink`] writing one export file.
pub trait Encoder: RowSink {
    /// Creates the temp file for `dest_dir/final_name`. `icc` is embedded if `s.embed_icc`.
    ///
    /// # Errors
    /// Settings of another format, or the temp file cannot be created.
    fn new_temp(
        dest_dir: &Path,
        final_name: &str,
        s: &ExportSettings,
        icc: &[u8],
        meta: &EncodedMetadata,
    ) -> Result<Self, ExportError>
    where
        Self: Sized;

    /// Writes the file after [`RowSink::finish`] and renames it to the final name.
    ///
    /// # Errors
    /// Not finished, the name is taken and `allow_replace` is false, or the filesystem.
    fn commit(self, allow_replace: bool) -> Result<PathBuf, ExportError>;
}
