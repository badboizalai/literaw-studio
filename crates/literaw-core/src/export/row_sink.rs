//! Rows handed to the encoder (SPEC-P11 `contracts/pyramid_types.rs`, REQ-P11-16).

/// Shape of the rows a [`RowSink`] receives: interleaved RGB, 16-bit little-endian.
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
