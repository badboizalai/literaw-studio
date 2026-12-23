//! Encoders (SPEC-P12): the atomic output file, the row-sink contract, JPEG, TIFF and PNG.

use std::io;
use std::path::{Path, PathBuf};

use super::metadata::EncodedMetadata;
use super::settings::ExportSettings;

pub mod atomic;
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

/// Shape of the rows a [`RowSink`] receives: interleaved RGB, 16-bit little-endian
/// (SPEC-P11 `contracts/pyramid_types.rs`).
// shortcut: the P11 types live here until the tile exporter lands; move them with it.
#[derive(Clone, Copy, Debug)]
pub struct RowInfo {
    pub width: u32,
    pub height: u32,
    pub channels: u8,
    pub bits: u8,
}

#[derive(Debug, thiserror::Error)]
pub enum SinkErr {
    #[error("disk")]
    Disk,
    #[error("permission")]
    Permission,
    #[error("io: {0}")]
    Io(String),
}

/// Receiver of rendered rows (SPEC-P11).
pub trait RowSink: Send {
    /// # Errors
    /// The row shape is not supported by this sink.
    fn begin(&mut self, info: RowInfo) -> Result<(), SinkErr>;
    /// `height` consecutive rows from `y0`, top to bottom, each row exactly once.
    ///
    /// # Errors
    /// Rows out of order or of the wrong size, or an output failure.
    fn push_band(&mut self, y0: u32, height: u32, rows: &[u8]) -> Result<(), SinkErr>;
    /// Drops the rows received so far (GPU device lost).
    ///
    /// # Errors
    /// An output failure.
    fn restart(&mut self) -> Result<(), SinkErr>;
    /// # Errors
    /// Rows are missing, or the encoder or the output failed.
    fn finish(&mut self) -> Result<(), SinkErr>;
    /// Cancel or error: removes the temp file.
    fn abort(&mut self);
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
