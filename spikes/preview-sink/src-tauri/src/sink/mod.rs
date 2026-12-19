//! Draft `PreviewSink` trait, 32-byte `LRPF` binary frame header, and baseline sinks
//! (per `specs/features/SPEC-F02-spike-preview-sink/contracts/preview-sink.md`).

#[cfg(all(windows, feature = "native-surface"))]
pub mod native_surface;
pub mod protocol;
pub mod shared_buffer;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Magic number `"LRPF"` (`0x4C525046`) at offset 0 of the 32-byte frame header.
pub const FRAME_HEADER_MAGIC: u32 = 0x4C52_5046;
/// Fixed size in bytes of the little-endian binary frame header.
pub const FRAME_HEADER_SIZE: usize = 32;

/// Flag bit 0: frame is settled/final (`is_final`).
pub const HEADER_FLAG_FINAL: u16 = 1 << 0;
/// Flag bit 1: frame carries a dirty rect (`has_dirty`).
pub const HEADER_FLAG_DIRTY: u16 = 1 << 1;

/// Logical preview session identifier.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SessionId(pub String);

impl From<&str> for SessionId {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

impl From<String> for SessionId {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl Default for SessionId {
    fn default() -> Self {
        Self("spike-0".to_owned())
    }
}

/// Pixel rectangle for partial (dirty-rect) updates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    /// Left offset in pixels.
    pub x: u32,
    /// Top offset in pixels.
    pub y: u32,
    /// Rectangle width in pixels.
    pub w: u32,
    /// Rectangle height in pixels.
    pub h: u32,
}

/// Pixel backing of a rendered preview frame.
pub enum FramePixels<'a> {
    /// CPU-mapped RGBA8 sRGB slice (used by Mode B and Mode C).
    CpuRgba8(&'a [u8]),
    /// GPU texture view (used by Mode A native swapchain probe).
    GpuTextureView(&'a wgpu::TextureView),
}

/// Tone-mapped preview frame ready for presentation (RGBA8 sRGB, `premultiplied = false`).
pub struct FrameHandle<'a> {
    /// Owning preview session.
    pub session_id: &'a SessionId,
    /// Monotonically increasing frame generation; UI drops older generations.
    pub frame_gen: u32,
    /// Mutation parameters version matching `dev_set_params`.
    pub params_version: u64,
    /// Pyramid level (`0` for spike).
    pub level: u8,
    /// `false` for interactive drag frames, `true` for settled frames.
    pub is_final: bool,
    /// Frame width in pixels.
    pub width: u32,
    /// Frame height in pixels.
    pub height: u32,
    /// Row stride in bytes (`>= width * 4`).
    pub stride: u32,
    /// Optional dirty region (`None` = full frame).
    pub dirty: Option<Rect>,
    /// Pixel payload (CPU slice or GPU view).
    pub pixels: FramePixels<'a>,
}

/// Preview sink transport variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SinkKind {
    /// Mode B: WebView2 SharedBuffer ring (3 slots) + WebGL2.
    SharedBuffer,
    /// Mode C1: QOI over custom protocol `literaw://frame/...`.
    ProtocolQoi,
    /// Mode C2: JPEG q92 over custom protocol `literaw://frame/...`.
    ProtocolJpeg,
    /// Mode C3: raw RGBA8 over Tauri IPC `Channel`.
    ChannelRaw,
    /// Mode A: native child HWND + wgpu swapchain.
    NativeSurface,
}

/// Capabilities exposed by a [`PreviewSink`] implementation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SinkCaps {
    /// Transport variant.
    pub kind: SinkKind,
    /// Maximum supported width in pixels.
    pub max_w: u32,
    /// Maximum supported height in pixels.
    pub max_h: u32,
    /// Whether presentation avoids GPU->CPU readback.
    pub zero_copy_gpu: bool,
    /// Whether pixel values survive transport bit-exact.
    pub bit_exact: bool,
}

/// Errors returned by [`PreviewSink`] operations (no panics across IPC/render boundaries).
#[derive(Debug, Error)]
pub enum SinkError {
    /// All ring slots are currently busy; scheduler should retain only the latest generation.
    #[error("busy")]
    Busy,
    /// Sink or operation is unsupported on the active platform/runtime.
    #[error("unsupported: {0}")]
    Unsupported(&'static str),
    /// Transport or I/O failure.
    #[error("io: {0}")]
    Io(String),
}

/// Preview presentation boundary between the wgpu render thread and the UI sink.
pub trait PreviewSink: Send {
    /// Reports sink capabilities.
    fn caps(&self) -> SinkCaps;

    /// Presents one rendered frame. Must not block for more than ~1 ms; return
    /// [`SinkError::Busy`] when no ring slot is free.
    ///
    /// # Errors
    /// Returns [`SinkError`] on busy ring, unsupported pixel format, or transport I/O failure.
    fn present(&mut self, frame: FrameHandle<'_>) -> Result<(), SinkError>;

    /// Releases a previously presented slot (Mode B); no-op for other modes.
    fn release(&mut self, slot: u8);

    /// Notifies the sink of a preview viewport resize.
    ///
    /// # Errors
    /// Returns [`SinkError`] if backing buffers cannot be resized.
    fn resize(&mut self, width: u32, height: u32) -> Result<(), SinkError>;
}

/// Pixel format tag stored in the 32-byte frame header.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u16)]
pub enum PixelFormat {
    /// RGBA8 sRGB (`format = 1`).
    Rgba8Srgb = 1,
    /// RGBA16F linear (`format = 2`, reserved).
    Rgba16Float = 2,
}

impl TryFrom<u16> for PixelFormat {
    type Error = HeaderError;

    fn try_from(value: u16) -> Result<Self, Self::Error> {
        match value {
            1 => Ok(Self::Rgba8Srgb),
            2 => Ok(Self::Rgba16Float),
            other => Err(HeaderError::InvalidFormat(other)),
        }
    }
}

/// 32-byte little-endian binary header shared by Mode B SharedBuffer and Mode C3 raw payloads
/// (`contracts/preview-sink.md` §2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameHeader {
    /// Must equal [`FRAME_HEADER_MAGIC`] (`0x4C525046`).
    pub magic: u32,
    /// Frame width in pixels.
    pub width: u32,
    /// Frame height in pixels.
    pub height: u32,
    /// Row stride in bytes (`>= width * 4`).
    pub stride: u32,
    /// Pixel format.
    pub format: PixelFormat,
    /// Final/settled frame flag (bit 0).
    pub is_final: bool,
    /// Dirty-rect flag (bit 1).
    pub has_dirty: bool,
    /// Monotonic frame generation (`gen` on the wire).
    pub frame_gen: u32,
    /// Parameters version (`params_version` on the wire).
    pub params_version: u64,
}

/// Errors decoding a 32-byte [`FrameHeader`].
#[derive(Debug, Error)]
pub enum HeaderError {
    /// Input slice is shorter than 32 bytes.
    #[error("header slice too short: got {0} bytes, need 32")]
    TooShort(usize),
    /// Magic bytes did not match `0x4C525046`.
    #[error("invalid header magic: {0:#010x}")]
    InvalidMagic(u32),
    /// Unknown pixel format discriminant.
    #[error("invalid pixel format: {0}")]
    InvalidFormat(u16),
}

impl FrameHeader {
    /// Builds a header from a [`FrameHandle`].
    #[must_use]
    pub const fn from_frame(frame: &FrameHandle<'_>) -> Self {
        Self {
            magic: FRAME_HEADER_MAGIC,
            width: frame.width,
            height: frame.height,
            stride: frame.stride,
            format: PixelFormat::Rgba8Srgb,
            is_final: frame.is_final,
            has_dirty: frame.dirty.is_some(),
            frame_gen: frame.frame_gen,
            params_version: frame.params_version,
        }
    }

    /// Encodes the header into 32 little-endian bytes.
    #[must_use]
    pub fn encode(&self) -> [u8; FRAME_HEADER_SIZE] {
        let mut out = [0_u8; FRAME_HEADER_SIZE];
        let mut flags = 0_u16;
        if self.is_final {
            flags |= HEADER_FLAG_FINAL;
        }
        if self.has_dirty {
            flags |= HEADER_FLAG_DIRTY;
        }
        out[0..4].copy_from_slice(&self.magic.to_le_bytes());
        out[4..8].copy_from_slice(&self.width.to_le_bytes());
        out[8..12].copy_from_slice(&self.height.to_le_bytes());
        out[12..16].copy_from_slice(&self.stride.to_le_bytes());
        out[16..18].copy_from_slice(&(self.format as u16).to_le_bytes());
        out[18..20].copy_from_slice(&flags.to_le_bytes());
        out[20..24].copy_from_slice(&self.frame_gen.to_le_bytes());
        out[24..32].copy_from_slice(&self.params_version.to_le_bytes());
        out
    }

    /// Decodes a 32-byte little-endian header.
    ///
    /// # Errors
    /// Returns [`HeaderError`] if the slice is truncated, magic mismatches, or format is unknown.
    pub fn decode(bytes: &[u8]) -> Result<Self, HeaderError> {
        if bytes.len() < FRAME_HEADER_SIZE {
            return Err(HeaderError::TooShort(bytes.len()));
        }
        let read_u32 = |off: usize| -> u32 {
            u32::from_le_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]])
        };
        let read_u16 = |off: usize| -> u16 { u16::from_le_bytes([bytes[off], bytes[off + 1]]) };
        let read_u64 = |off: usize| -> u64 {
            u64::from_le_bytes([
                bytes[off],
                bytes[off + 1],
                bytes[off + 2],
                bytes[off + 3],
                bytes[off + 4],
                bytes[off + 5],
                bytes[off + 6],
                bytes[off + 7],
            ])
        };

        let magic = read_u32(0);
        if magic != FRAME_HEADER_MAGIC {
            return Err(HeaderError::InvalidMagic(magic));
        }
        let format = PixelFormat::try_from(read_u16(16))?;
        let flags = read_u16(18);
        Ok(Self {
            magic,
            width: read_u32(4),
            height: read_u32(8),
            stride: read_u32(12),
            format,
            is_final: (flags & HEADER_FLAG_FINAL) != 0,
            has_dirty: (flags & HEADER_FLAG_DIRTY) != 0,
            frame_gen: read_u32(20),
            params_version: read_u64(24),
        })
    }
}

/// Shared atomic counters updated by [`NullSink`] for headless validation reporting.
#[derive(Debug, Default)]
pub struct NullSinkCounters {
    presented: std::sync::atomic::AtomicU64,
    bad_barcode: std::sync::atomic::AtomicU64,
    torn: std::sync::atomic::AtomicU64,
    time_travel: std::sync::atomic::AtomicU64,
}

/// Serializable snapshot of [`NullSinkCounters`].
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct NullSinkSummary {
    /// Frames received by the sink.
    pub presented: u64,
    /// Frames whose decoded top barcode did not match `frame_gen`.
    pub bad_barcode: u64,
    /// Frames whose top and bottom barcodes differed.
    pub torn: u64,
    /// Frames presented with `frame_gen < previous_gen`.
    pub time_travel: u64,
}

impl NullSinkCounters {
    /// Returns a point-in-time snapshot of the validation counters.
    #[must_use]
    pub fn snapshot(&self) -> NullSinkSummary {
        use std::sync::atomic::Ordering::Relaxed;
        NullSinkSummary {
            presented: self.presented.load(Relaxed),
            bad_barcode: self.bad_barcode.load(Relaxed),
            torn: self.torn.load(Relaxed),
            time_travel: self.time_travel.load(Relaxed),
        }
    }
}

/// Headless sink used for CLI benchmarking and verification: verifies barcode integrity on
/// presented frames and discards pixel data without blocking.
#[derive(Debug)]
pub struct NullSink {
    barcode_cfg: crate::barcode::BarcodeConfig,
    verify_barcode: bool,
    last_gen: u32,
    counters: std::sync::Arc<NullSinkCounters>,
}

impl NullSink {
    /// Creates a headless sink with optional per-frame barcode verification and shared counters.
    #[must_use]
    pub fn new(
        barcode_cfg: crate::barcode::BarcodeConfig,
        verify_barcode: bool,
    ) -> (Self, std::sync::Arc<NullSinkCounters>) {
        let counters = std::sync::Arc::new(NullSinkCounters::default());
        (
            Self {
                barcode_cfg,
                verify_barcode,
                last_gen: 0,
                counters: std::sync::Arc::clone(&counters),
            },
            counters,
        )
    }
}

impl PreviewSink for NullSink {
    fn caps(&self) -> SinkCaps {
        SinkCaps {
            kind: SinkKind::ChannelRaw,
            max_w: 3840,
            max_h: 2160,
            zero_copy_gpu: false,
            bit_exact: true,
        }
    }

    fn present(&mut self, frame: FrameHandle<'_>) -> Result<(), SinkError> {
        use std::sync::atomic::Ordering::Relaxed;
        let _send_span = tracing::info_span!(
            "send",
            gen = frame.frame_gen,
            width = frame.width,
            height = frame.height
        )
        .entered();

        if frame.frame_gen < self.last_gen {
            self.counters.time_travel.fetch_add(1, Relaxed);
        }
        self.last_gen = frame.frame_gen;

        if self.verify_barcode
            && let FramePixels::CpuRgba8(bytes) = frame.pixels
        {
            match (
                crate::barcode::decode_barcode_rgba(
                    bytes,
                    frame.width,
                    frame.height,
                    frame.stride,
                    self.barcode_cfg,
                ),
                crate::barcode::decode_barcode_bottom_rgba(
                    bytes,
                    frame.width,
                    frame.height,
                    frame.stride,
                    self.barcode_cfg,
                ),
            ) {
                (Ok(top), Ok(bottom)) => {
                    if top != frame.frame_gen {
                        self.counters.bad_barcode.fetch_add(1, Relaxed);
                    }
                    if top != bottom {
                        self.counters.torn.fetch_add(1, Relaxed);
                    }
                }
                _ => {
                    self.counters.bad_barcode.fetch_add(1, Relaxed);
                }
            }
        }
        self.counters.presented.fetch_add(1, Relaxed);
        Ok(())
    }

    fn release(&mut self, _slot: u8) {}

    fn resize(&mut self, _width: u32, _height: u32) -> Result<(), SinkError> {
        Ok(())
    }
}
