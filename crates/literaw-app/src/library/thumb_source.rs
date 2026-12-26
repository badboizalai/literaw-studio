//! Thumbnail source abstraction (`ThumbSource`), isolated child decoder pool
//! (`ProcessThumbSource`, ADR-014 / DEC-018), dev-only in-process decoder (`decoder-inproc`),
//! and Lanczos3 (`fast_image_resize`) + `turbojpeg` q85 encoding (SPEC-U02 REQ-U02-05/-06/-21).

use std::collections::VecDeque;
use std::io::{self, Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, PoisonError};

use fast_image_resize::images::Image as FirImage;
use fast_image_resize::{FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer};
use literaw_raw::orientation::Transform;
use literaw_raw::{DecodeLimits, FileKind, RawError, RawSource, embedded_preview, sniff};
use tokio_util::sync::CancellationToken;
use turbojpeg::{Compressor, Decompressor, PixelFormat, Subsamp};

use crate::ipc::error::ErrorCode;
use crate::library::ImageKind;

/// Ready marker written by the decoder child before reading requests so any host/test preamble
/// on stdout is skipped cleanly.
const READY_MAGIC: &[u8; 8] = b"LRDEC01\0";
/// Maximum preamble bytes skipped while waiting for `READY_MAGIC`.
const MAX_PREAMBLE_BYTES: usize = 64 * 1024;
/// Maximum preview edge requested from `literaw-raw::embedded_preview` (plan §2.3).
const PREVIEW_MAX_EDGE: u32 = 2560;
/// Maximum accepted single frame byte length over local pipe (64 MiB defensive cap).
const MAX_FRAME_BYTES: usize = 64 * 1024 * 1024;
/// Default JPEG quality for cached thumbnails (REQ-U02-05, thumb-protocol.md §4).
const THUMB_JPEG_QUALITY: i32 = 85;
/// Long edge of small and large cached thumbnails (REQ-U02-05).
const SMALL_EDGE: u32 = 256;
const LARGE_EDGE: u32 = 1024;
/// Request kind bit: a `u32` preview edge follows.
const PREVIEW_FLAG: u8 = 0x80;

const STATUS_OK: u8 = 0;
const STATUS_NO_EMBEDDED: u8 = 1;
const STATUS_DECODE_ERR: u8 = 2;
const STATUS_IO_ERR: u8 = 3;

/// Where a thumbnail's pixels came from (`thumbs.source` in `index.sql`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThumbOrigin {
    Embedded,
    HalfSize,
    Edited,
}

impl ThumbOrigin {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Embedded => "embedded",
            Self::HalfSize => "halfsize",
            Self::Edited => "edited",
        }
    }

    #[must_use]
    pub fn from_db_str(s: &str) -> Option<Self> {
        match s {
            "embedded" => Some(Self::Embedded),
            "halfsize" => Some(Self::HalfSize),
            "edited" => Some(Self::Edited),
            _ => None,
        }
    }

    const fn to_wire(self) -> u8 {
        match self {
            Self::Embedded => 0,
            Self::HalfSize => 1,
            Self::Edited => 2,
        }
    }

    const fn from_wire(v: u8) -> Option<Self> {
        match v {
            0 => Some(Self::Embedded),
            1 => Some(Self::HalfSize),
            2 => Some(Self::Edited),
            _ => None,
        }
    }
}

/// One JPEG-encoded thumbnail (q85, 4:2:0, no EXIF).
#[derive(Debug, Clone)]
pub struct EncodedThumb {
    pub jpeg: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

/// Pair of 256 px and 1024 px thumbnails generated in one read.
#[derive(Debug, Clone)]
pub struct GeneratedThumbs {
    pub small: EncodedThumb,
    pub large: EncodedThumb,
    pub source_width: u32,
    pub source_height: u32,
    pub orientation: u8,
    pub origin: ThumbOrigin,
}

/// Errors from [`ThumbSource`] and [`HalfSizeFallback`]. Messages never carry file paths
/// (REQ-U02-26).
#[derive(Debug, thiserror::Error)]
pub enum ThumbSourceError {
    #[error("no embedded preview available")]
    NoEmbeddedPreview,
    #[error("thumbnail decoder process crashed")]
    DecoderCrashed,
    #[error("thumbnail generation cancelled")]
    Cancelled,
    #[error("thumbnail decode failed: {0:?}")]
    Decode(ErrorCode),
    #[error("thumbnail I/O error: {0:?}")]
    Io(io::ErrorKind),
    #[error("thumbnail codec error: {0}")]
    Codec(String),
}

impl ThumbSourceError {
    /// Maps an error to the F04 [`ErrorCode`] persisted in `images.error_code`.
    #[must_use]
    pub const fn error_code(&self) -> ErrorCode {
        match self {
            Self::Decode(code) => *code,
            Self::Io(io::ErrorKind::NotFound) => ErrorCode::NotFound,
            Self::Io(io::ErrorKind::PermissionDenied) => ErrorCode::Permission,
            Self::Cancelled => ErrorCode::Cancelled,
            Self::NoEmbeddedPreview | Self::DecoderCrashed | Self::Io(_) | Self::Codec(_) => {
                ErrorCode::DecodeCorrupt
            }
        }
    }
}

/// Source of 256 + 1024 px thumbnails (isolated decoder process or dev-only in-process).
pub trait ThumbSource: Send + Sync {
    /// Extracts / decodes `path` (expecting `expected_kind`) into oriented 256 & 1024 px JPEGs.
    ///
    /// # Errors
    /// [`ThumbSourceError`] on missing preview, corrupt/mismatched file, crash, or cancellation.
    fn generate(
        &self,
        path: &Path,
        expected_kind: ImageKind,
        cancel: &CancellationToken,
    ) -> Result<GeneratedThumbs, ThumbSourceError>;

    /// Oriented JPEG with long edge ≤ `edge` for the loupe (`literaw://preview`).
    ///
    /// # Errors
    /// As for [`Self::generate`]; [`ThumbSourceError::NoEmbeddedPreview`] if unsupported.
    fn preview(
        &self,
        _path: &Path,
        _expected_kind: ImageKind,
        _edge: u32,
        _cancel: &CancellationToken,
    ) -> Result<EncodedThumb, ThumbSourceError> {
        Err(ThumbSourceError::NoEmbeddedPreview)
    }

    /// Total number of decoder child restarts after crashes in this session.
    fn restart_count(&self) -> u64 {
        0
    }
}

/// Optional fallback used when a RAW file has no usable embedded JPEG preview (REQ-U02-05).
pub trait HalfSizeFallback: Send + Sync {
    /// Renders oriented 256 & 1024 px JPEGs from a half-size render (origin = [`ThumbOrigin::HalfSize`]).
    ///
    /// # Errors
    /// [`ThumbSourceError`] on decode failure or cancellation.
    fn render_half_size(
        &self,
        path: &Path,
        cancel: &CancellationToken,
    ) -> Result<GeneratedThumbs, ThumbSourceError>;
}

/// Recommended default decoder process pool size (T-U02-01 spike + thumb-protocol.md §3):
/// 1 process on ≤ 2 cores, 2 processes otherwise.
#[must_use]
pub fn default_pool_size() -> usize {
    let cores = std::thread::available_parallelism().map_or(2, std::num::NonZeroUsize::get);
    (cores / 2).clamp(1, 2)
}

/// Configuration for [`ProcessThumbSource`].
#[derive(Debug, Clone)]
pub struct DecoderProcessConfig {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub pool_size: usize,
}

impl DecoderProcessConfig {
    /// Uses the current executable with `--thumb-decoder`.
    ///
    /// # Errors
    /// Propagates [`std::env::current_exe`] I/O errors.
    pub fn current_exe(pool_size: usize) -> io::Result<Self> {
        Ok(Self {
            program: std::env::current_exe()?,
            args: vec!["--thumb-decoder".into()],
            pool_size: pool_size.max(1),
        })
    }
}

struct ChildWorker {
    child: Child,
    stdin: ChildStdin,
    stdout: ChildStdout,
}

impl ChildWorker {
    fn spawn(cfg: &DecoderProcessConfig) -> io::Result<Self> {
        let mut child = Command::new(&cfg.program)
            .args(&cfg.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| io::Error::other("child stdin unavailable"))?;
        let mut stdout = child
            .stdout
            .take()
            .ok_or_else(|| io::Error::other("child stdout unavailable"))?;
        wait_for_ready_magic(&mut stdout)?;
        Ok(Self {
            child,
            stdin,
            stdout,
        })
    }

    fn request(
        &mut self,
        path: &Path,
        kind: ImageKind,
        preview_edge: Option<u32>,
    ) -> io::Result<Result<GeneratedThumbs, ThumbSourceError>> {
        let path_str = path
            .to_str()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "non-utf8 path"))?;
        let path_bytes = path_str.as_bytes();
        let path_len = u32::try_from(path_bytes.len())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "path too long"))?;

        if let Some(edge) = preview_edge {
            self.stdin.write_all(&[kind_to_wire(kind) | PREVIEW_FLAG])?;
            self.stdin.write_all(&edge.to_le_bytes())?;
        } else {
            self.stdin.write_all(&[kind_to_wire(kind)])?;
        }
        self.stdin.write_all(&path_len.to_le_bytes())?;
        self.stdin.write_all(path_bytes)?;
        self.stdin.flush()?;

        read_response(&mut self.stdout)
    }

    fn terminate(mut self) {
        drop(self.stdin);
        if let Ok(None) = self.child.try_wait() {
            let _ = self.child.kill();
        }
        let _ = self.child.wait();
    }
}

struct PoolState {
    idle: VecDeque<Option<ChildWorker>>,
}

/// Multi-process isolated thumbnail decoder pool (ADR-014, DEC-018, REQ-U02-21).
///
/// If a child crashes while decoding a hostile/corrupt file, the dead process is reaped, a fresh
/// replacement child is spawned in its slot, [`Self::restart_count`] increments by 1, and
/// [`ThumbSourceError::DecoderCrashed`] is returned so the caller marks `crash_marked = 1`.
pub struct ProcessThumbSource {
    cfg: DecoderProcessConfig,
    pool: Mutex<PoolState>,
    available: Condvar,
    restarts: AtomicU64,
}

impl ProcessThumbSource {
    #[must_use]
    pub fn new(mut cfg: DecoderProcessConfig) -> Self {
        cfg.pool_size = cfg.pool_size.max(1);
        let mut idle = VecDeque::with_capacity(cfg.pool_size);
        for _ in 0..cfg.pool_size {
            idle.push_back(None);
        }
        Self {
            cfg,
            pool: Mutex::new(PoolState { idle }),
            available: Condvar::new(),
            restarts: AtomicU64::new(0),
        }
    }

    fn checkout(&self) -> Option<ChildWorker> {
        let mut st = self.pool.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            if let Some(slot) = st.idle.pop_front() {
                return slot;
            }
            st = self
                .available
                .wait(st)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    fn checkin(&self, worker: Option<ChildWorker>) {
        let mut st = self.pool.lock().unwrap_or_else(PoisonError::into_inner);
        st.idle.push_back(worker);
        self.available.notify_one();
    }
}

impl Drop for ProcessThumbSource {
    fn drop(&mut self) {
        let mut st = self.pool.lock().unwrap_or_else(PoisonError::into_inner);
        while let Some(slot) = st.idle.pop_front() {
            if let Some(worker) = slot {
                worker.terminate();
            }
        }
    }
}

impl ProcessThumbSource {
    fn run(
        &self,
        path: &Path,
        expected_kind: ImageKind,
        preview_edge: Option<u32>,
        cancel: &CancellationToken,
    ) -> Result<GeneratedThumbs, ThumbSourceError> {
        if cancel.is_cancelled() {
            return Err(ThumbSourceError::Cancelled);
        }
        let mut slot = self.checkout();
        // Ensure the slot is always returned to the pool even on early exit.
        let result = (|| {
            let worker = match slot.take() {
                Some(w) => w,
                None => {
                    ChildWorker::spawn(&self.cfg).map_err(|e| ThumbSourceError::Io(e.kind()))?
                }
            };
            let mut worker = worker;
            if let Ok(res) = worker.request(path, expected_kind, preview_edge) {
                slot = Some(worker);
                res
            } else {
                // Pipe broke or child died: reap and restart the worker immediately.
                worker.terminate();
                self.restarts.fetch_add(1, Ordering::SeqCst);
                slot = ChildWorker::spawn(&self.cfg).ok();
                Err(ThumbSourceError::DecoderCrashed)
            }
        })();
        self.checkin(slot);
        result
    }
}

impl ThumbSource for ProcessThumbSource {
    fn generate(
        &self,
        path: &Path,
        expected_kind: ImageKind,
        cancel: &CancellationToken,
    ) -> Result<GeneratedThumbs, ThumbSourceError> {
        self.run(path, expected_kind, None, cancel)
    }

    fn preview(
        &self,
        path: &Path,
        expected_kind: ImageKind,
        edge: u32,
        cancel: &CancellationToken,
    ) -> Result<EncodedThumb, ThumbSourceError> {
        self.run(path, expected_kind, Some(edge), cancel)
            .map(|thumbs| thumbs.large)
    }

    fn restart_count(&self) -> u64 {
        self.restarts.load(Ordering::SeqCst)
    }
}

/// Dev-only in-process thumbnail source (`decoder-inproc` feature; plan §6).
#[cfg(feature = "decoder-inproc")]
#[derive(Debug, Default, Clone, Copy)]
pub struct InProcThumbSource;

#[cfg(feature = "decoder-inproc")]
impl ThumbSource for InProcThumbSource {
    fn generate(
        &self,
        path: &Path,
        expected_kind: ImageKind,
        cancel: &CancellationToken,
    ) -> Result<GeneratedThumbs, ThumbSourceError> {
        decode_and_build_thumbs(path, expected_kind, cancel)
    }

    fn preview(
        &self,
        path: &Path,
        expected_kind: ImageKind,
        edge: u32,
        cancel: &CancellationToken,
    ) -> Result<EncodedThumb, ThumbSourceError> {
        decode_and_build(path, expected_kind, edge, cancel).map(|thumbs| thumbs.large)
    }
}

/// Entry point for the `literaw-app --thumb-decoder` child process.
#[must_use]
pub fn run_decoder_worker_stdio() -> i32 {
    run_decoder_worker_stdio_with_hook(decode_and_build_thumbs)
}

/// Runs the framed stdin/stdout decoder worker loop using `handler` (useful for crash tests).
#[must_use]
pub fn run_decoder_worker_stdio_with_hook<F>(mut handler: F) -> i32
where
    F: FnMut(&Path, ImageKind, &CancellationToken) -> Result<GeneratedThumbs, ThumbSourceError>,
{
    let mut stdin = io::stdin().lock();
    let mut stdout = io::stdout().lock();
    if stdout.write_all(READY_MAGIC).is_err() || stdout.flush().is_err() {
        return 1;
    }
    let cancel = CancellationToken::new();
    loop {
        let mut kind_buf = [0u8; 1];
        match stdin.read_exact(&mut kind_buf) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return 0,
            Err(_) => return 1,
        }
        let Some(kind) = kind_from_wire(kind_buf[0] & !PREVIEW_FLAG) else {
            return 2;
        };
        let preview_edge = if kind_buf[0] & PREVIEW_FLAG == 0 {
            None
        } else {
            let Ok(edge) = read_u32(&mut stdin) else {
                return 1;
            };
            Some(edge)
        };
        let Ok(len) = read_u32(&mut stdin) else {
            return 1;
        };
        let len = len as usize;
        if len > MAX_FRAME_BYTES {
            return 2;
        }
        let mut path_bytes = vec![0u8; len];
        if stdin.read_exact(&mut path_bytes).is_err() {
            return 1;
        }
        let Ok(path_str) = String::from_utf8(path_bytes) else {
            if write_error_response(
                &mut stdout,
                &ThumbSourceError::Decode(ErrorCode::InvalidArg),
            )
            .is_err()
            {
                return 1;
            }
            continue;
        };
        let path = Path::new(&path_str);
        let res = match preview_edge {
            Some(edge) => decode_and_build(path, kind, edge, &cancel),
            None => handler(path, kind, &cancel),
        };
        let write_res = match res {
            Ok(thumbs) => write_ok_response(&mut stdout, &thumbs),
            Err(err) => write_error_response(&mut stdout, &err),
        };
        if write_res.is_err() || stdout.flush().is_err() {
            return 1;
        }
    }
}

/// Core thumbnail decode + orientation + Lanczos3 resize + turbojpeg q85 encode pipeline.
/// Never calls full RAW mosaic decode (`LibRawDecoder::decode`).
///
/// # Errors
/// [`ThumbSourceError`] on missing preview, magic mismatch, corrupt image, I/O error, or cancel.
pub fn decode_and_build_thumbs(
    path: &Path,
    expected_kind: ImageKind,
    cancel: &CancellationToken,
) -> Result<GeneratedThumbs, ThumbSourceError> {
    decode_and_build(path, expected_kind, LARGE_EDGE, cancel)
}

fn decode_and_build(
    path: &Path,
    expected_kind: ImageKind,
    large_edge: u32,
    cancel: &CancellationToken,
) -> Result<GeneratedThumbs, ThumbSourceError> {
    if cancel.is_cancelled() {
        return Err(ThumbSourceError::Cancelled);
    }
    let meta = std::fs::metadata(path).map_err(|e| ThumbSourceError::Io(e.kind()))?;
    if meta.len() == 0 {
        return Err(ThumbSourceError::Decode(ErrorCode::DecodeCorrupt));
    }

    let (rgb, width, height, orientation) = match expected_kind {
        ImageKind::Raw => decode_raw_embedded(path, cancel)?,
        ImageKind::Jpeg => decode_jpeg_file(path)?,
        ImageKind::Png => decode_png_file(path)?,
        ImageKind::Tiff => decode_tiff_file(path)?,
    };

    if cancel.is_cancelled() {
        return Err(ThumbSourceError::Cancelled);
    }

    let (upright_rgb, up_w, up_h) = apply_orientation(rgb, width, height, orientation);
    resize_and_encode_at(
        upright_rgb,
        up_w,
        up_h,
        orientation,
        ThumbOrigin::Embedded,
        large_edge,
    )
}

fn decode_raw_embedded(
    path: &Path,
    cancel: &CancellationToken,
) -> Result<(Vec<u8>, u32, u32, u8), ThumbSourceError> {
    let limits = DecodeLimits::default();
    let src = RawSource::open(path, &limits, cancel).map_err(|e| map_raw_error(&e))?;
    let preview = embedded_preview(&src, PREVIEW_MAX_EDGE, &limits)
        .map_err(|e| map_raw_error(&e))?
        .ok_or(ThumbSourceError::NoEmbeddedPreview)?;
    let (rgb, w, h) = decompress_jpeg(&preview.jpeg)?;
    Ok((rgb, w, h, preview.orientation))
}

fn decode_jpeg_file(path: &Path) -> Result<(Vec<u8>, u32, u32, u8), ThumbSourceError> {
    let bytes = std::fs::read(path).map_err(|e| ThumbSourceError::Io(e.kind()))?;
    if sniff(&bytes[..bytes.len().min(64)]) != FileKind::Jpeg {
        return Err(ThumbSourceError::Decode(ErrorCode::DecodeCorrupt));
    }
    // Reject truncated JPEGs lacking an EOI marker (libjpeg-turbo can otherwise warn & fill grey).
    if !bytes.windows(2).rev().any(|w| w == [0xFF, 0xD9]) {
        return Err(ThumbSourceError::Decode(ErrorCode::DecodeCorrupt));
    }
    let orientation = read_exif_orientation(&bytes).unwrap_or(1);
    let (rgb, w, h) = decompress_jpeg(&bytes)?;
    Ok((rgb, w, h, orientation))
}

fn decode_png_file(path: &Path) -> Result<(Vec<u8>, u32, u32, u8), ThumbSourceError> {
    let bytes = std::fs::read(path).map_err(|e| ThumbSourceError::Io(e.kind()))?;
    if sniff(&bytes[..bytes.len().min(64)]) != FileKind::Png {
        return Err(ThumbSourceError::Decode(ErrorCode::DecodeCorrupt));
    }
    let mut decoder = png::Decoder::new(Cursor::new(&bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder
        .read_info()
        .map_err(|_| ThumbSourceError::Decode(ErrorCode::DecodeCorrupt))?;
    let buf_size = reader
        .output_buffer_size()
        .ok_or(ThumbSourceError::Decode(ErrorCode::DecodeLimit))?;
    let mut buf = vec![0u8; buf_size];
    let info = reader
        .next_frame(&mut buf)
        .map_err(|_| ThumbSourceError::Decode(ErrorCode::DecodeCorrupt))?;
    let data = &buf[..info.buffer_size()];
    let rgb = match info.color_type {
        png::ColorType::Rgb => data.to_vec(),
        png::ColorType::Rgba => data
            .chunks_exact(4)
            .flat_map(|px| [px[0], px[1], px[2]])
            .collect(),
        png::ColorType::Grayscale => data.iter().flat_map(|&g| [g, g, g]).collect(),
        png::ColorType::GrayscaleAlpha => data
            .chunks_exact(2)
            .flat_map(|px| [px[0], px[0], px[0]])
            .collect(),
        png::ColorType::Indexed => {
            return Err(ThumbSourceError::Decode(ErrorCode::DecodeCorrupt));
        }
    };
    Ok((rgb, info.width, info.height, 1))
}

fn decode_tiff_file(path: &Path) -> Result<(Vec<u8>, u32, u32, u8), ThumbSourceError> {
    let bytes = std::fs::read(path).map_err(|e| ThumbSourceError::Io(e.kind()))?;
    let kind = sniff(&bytes[..bytes.len().min(64)]);
    if !matches!(kind, FileKind::Tiff | FileKind::TiffBasedRaw) {
        return Err(ThumbSourceError::Decode(ErrorCode::DecodeCorrupt));
    }
    let orientation = read_exif_orientation(&bytes).unwrap_or(1);
    let mut decoder = tiff::decoder::Decoder::new(Cursor::new(&bytes))
        .map_err(|_| ThumbSourceError::Decode(ErrorCode::DecodeCorrupt))?;
    let (w, h) = decoder
        .dimensions()
        .map_err(|_| ThumbSourceError::Decode(ErrorCode::DecodeCorrupt))?;
    let color = decoder
        .colortype()
        .map_err(|_| ThumbSourceError::Decode(ErrorCode::DecodeCorrupt))?;
    let image = decoder
        .read_image()
        .map_err(|_| ThumbSourceError::Decode(ErrorCode::DecodeCorrupt))?;

    let rgb = match image {
        tiff::decoder::DecodingResult::U8(v) => samples_to_rgb8(&v, color)?,
        tiff::decoder::DecodingResult::U16(v) => {
            let down: Vec<u8> = v.iter().map(|&s| (s >> 8) as u8).collect();
            samples_to_rgb8(&down, color)?
        }
        _ => return Err(ThumbSourceError::Decode(ErrorCode::DecodeCorrupt)),
    };
    Ok((rgb, w, h, orientation))
}

fn samples_to_rgb8(samples: &[u8], color: tiff::ColorType) -> Result<Vec<u8>, ThumbSourceError> {
    match color {
        tiff::ColorType::RGB(_) => Ok(samples.to_vec()),
        tiff::ColorType::RGBA(_) => Ok(samples
            .chunks_exact(4)
            .flat_map(|px| [px[0], px[1], px[2]])
            .collect()),
        tiff::ColorType::Gray(_) => Ok(samples.iter().flat_map(|&g| [g, g, g]).collect()),
        tiff::ColorType::GrayA(_) => Ok(samples
            .chunks_exact(2)
            .flat_map(|px| [px[0], px[0], px[0]])
            .collect()),
        _ => Err(ThumbSourceError::Decode(ErrorCode::DecodeCorrupt)),
    }
}

fn decompress_jpeg(bytes: &[u8]) -> Result<(Vec<u8>, u32, u32), ThumbSourceError> {
    let mut dec = Decompressor::new().map_err(|e| ThumbSourceError::Codec(e.to_string()))?;
    let hdr = dec
        .read_header(bytes)
        .map_err(|_| ThumbSourceError::Decode(ErrorCode::DecodeCorrupt))?;
    if hdr.width == 0 || hdr.height == 0 {
        return Err(ThumbSourceError::Decode(ErrorCode::DecodeCorrupt));
    }
    let w =
        u32::try_from(hdr.width).map_err(|_| ThumbSourceError::Decode(ErrorCode::DecodeLimit))?;
    let h =
        u32::try_from(hdr.height).map_err(|_| ThumbSourceError::Decode(ErrorCode::DecodeLimit))?;
    let len = hdr
        .width
        .checked_mul(hdr.height)
        .and_then(|n| n.checked_mul(3))
        .ok_or(ThumbSourceError::Decode(ErrorCode::DecodeLimit))?;
    let mut rgb = vec![0u8; len];
    dec.decompress(
        bytes,
        turbojpeg::Image {
            pixels: &mut rgb[..],
            width: hdr.width,
            pitch: hdr.width * 3,
            height: hdr.height,
            format: PixelFormat::RGB,
        },
    )
    .map_err(|_| ThumbSourceError::Decode(ErrorCode::DecodeCorrupt))?;
    Ok((rgb, w, h))
}

fn read_exif_orientation(bytes: &[u8]) -> Option<u8> {
    let exif = exif::Reader::new()
        .read_from_container(&mut Cursor::new(bytes))
        .ok()?;
    let field = exif.get_field(exif::Tag::Orientation, exif::In::PRIMARY)?;
    let val = field.value.get_uint(0)?;
    u8::try_from(val).ok().filter(|&o| (1..=8).contains(&o))
}

/// Applies EXIF orientation `1..=8` to an RGB8 raster.
#[must_use]
pub fn apply_orientation(rgb: Vec<u8>, w: u32, h: u32, orientation: u8) -> (Vec<u8>, u32, u32) {
    if orientation <= 1 {
        return (rgb, w, h);
    }
    let Some(t) = Transform::from_exif(orientation) else {
        return (rgb, w, h);
    };
    let (uw, uh) = if t.transpose { (h, w) } else { (w, h) };
    let (ws, hs, uws) = (w as usize, h as usize, uw as usize);
    let mut out = vec![0u8; rgb.len()];
    for r in 0..hs {
        for c in 0..ws {
            let (dr, dc) = t.map(hs, ws, r, c);
            let src = (r * ws + c) * 3;
            let dst = (dr * uws + dc) * 3;
            out[dst..dst + 3].copy_from_slice(&rgb[src..src + 3]);
        }
    }
    (out, uw, uh)
}

/// Downscales `rgb` (`w`×`h`) via Lanczos3 (`fast_image_resize`) and encodes 256 & 1024 px JPEG
/// q85 4:2:0 thumbnails without EXIF.
///
/// # Errors
/// [`ThumbSourceError::Codec`] if resize or JPEG encoding fails.
pub fn resize_and_encode(
    rgb: Vec<u8>,
    w: u32,
    h: u32,
    orientation: u8,
    origin: ThumbOrigin,
) -> Result<GeneratedThumbs, ThumbSourceError> {
    resize_and_encode_at(rgb, w, h, orientation, origin, LARGE_EDGE)
}

fn resize_and_encode_at(
    rgb: Vec<u8>,
    w: u32,
    h: u32,
    orientation: u8,
    origin: ThumbOrigin,
    large_edge: u32,
) -> Result<GeneratedThumbs, ThumbSourceError> {
    let src = FirImage::from_vec_u8(w, h, rgb, PixelType::U8x3)
        .map_err(|e| ThumbSourceError::Codec(e.to_string()))?;
    let mut resizer = Resizer::new();
    let opts = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::Lanczos3));
    let mut comp = Compressor::new().map_err(|e| ThumbSourceError::Codec(e.to_string()))?;
    comp.set_quality(THUMB_JPEG_QUALITY)
        .map_err(|e| ThumbSourceError::Codec(e.to_string()))?;
    comp.set_subsamp(Subsamp::Sub2x2)
        .map_err(|e| ThumbSourceError::Codec(e.to_string()))?;

    let (lw, lh) = fit_dims(w, h, large_edge);
    let large_img = if (lw, lh) == (w, h) {
        None
    } else {
        let mut dst = FirImage::new(lw, lh, PixelType::U8x3);
        resizer
            .resize(&src, &mut dst, &opts)
            .map_err(|e| ThumbSourceError::Codec(e.to_string()))?;
        Some(dst)
    };
    let large_ref = large_img.as_ref().unwrap_or(&src);
    let large_jpeg = encode_rgb(&mut comp, large_ref.buffer(), lw, lh)?;

    let (sw, sh) = fit_dims(lw, lh, SMALL_EDGE);
    let small_img = if (sw, sh) == (lw, lh) {
        None
    } else {
        let mut dst = FirImage::new(sw, sh, PixelType::U8x3);
        resizer
            .resize(large_ref, &mut dst, &opts)
            .map_err(|e| ThumbSourceError::Codec(e.to_string()))?;
        Some(dst)
    };
    let small_jpeg = if let Some(ref img) = small_img {
        encode_rgb(&mut comp, img.buffer(), sw, sh)?
    } else {
        large_jpeg.clone()
    };

    Ok(GeneratedThumbs {
        small: EncodedThumb {
            jpeg: small_jpeg,
            width: sw,
            height: sh,
        },
        large: EncodedThumb {
            jpeg: large_jpeg,
            width: lw,
            height: lh,
        },
        source_width: w,
        source_height: h,
        orientation,
        origin,
    })
}

fn encode_rgb(
    comp: &mut Compressor,
    rgb: &[u8],
    w: u32,
    h: u32,
) -> Result<Vec<u8>, ThumbSourceError> {
    let (wu, hu) = (w as usize, h as usize);
    comp.compress_to_vec(turbojpeg::Image {
        pixels: rgb,
        width: wu,
        pitch: wu * 3,
        height: hu,
        format: PixelFormat::RGB,
    })
    .map_err(|e| ThumbSourceError::Codec(e.to_string()))
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn fit_dims(w: u32, h: u32, max_long: u32) -> (u32, u32) {
    let long = w.max(h);
    if long <= max_long || long == 0 {
        return (w.max(1), h.max(1));
    }
    let scale = f64::from(max_long) / f64::from(long);
    if w >= h {
        let dh = (f64::from(h) * scale)
            .round()
            .clamp(1.0, f64::from(max_long)) as u32;
        (max_long, dh)
    } else {
        let dw = (f64::from(w) * scale)
            .round()
            .clamp(1.0, f64::from(max_long)) as u32;
        (dw, max_long)
    }
}

fn map_raw_error(err: &RawError) -> ThumbSourceError {
    match err {
        RawError::Cancelled => ThumbSourceError::Cancelled,
        RawError::NotFound => ThumbSourceError::Decode(ErrorCode::NotFound),
        RawError::Permission => ThumbSourceError::Decode(ErrorCode::Permission),
        RawError::Io { kind } => ThumbSourceError::Io(*kind),
        RawError::NotRaw { .. } | RawError::Unsupported { .. } => {
            ThumbSourceError::Decode(ErrorCode::DecodeUnsupportedCamera)
        }
        RawError::Corrupt { .. } | RawError::Truncated => {
            ThumbSourceError::Decode(ErrorCode::DecodeCorrupt)
        }
        RawError::Limit { .. } => ThumbSourceError::Decode(ErrorCode::DecodeLimit),
        RawError::Oom => ThumbSourceError::Decode(ErrorCode::Oom),
        RawError::Internal { .. } => ThumbSourceError::Decode(ErrorCode::Unknown),
    }
}

const fn kind_to_wire(kind: ImageKind) -> u8 {
    match kind {
        ImageKind::Raw => 0,
        ImageKind::Jpeg => 1,
        ImageKind::Tiff => 2,
        ImageKind::Png => 3,
    }
}

const fn kind_from_wire(b: u8) -> Option<ImageKind> {
    match b {
        0 => Some(ImageKind::Raw),
        1 => Some(ImageKind::Jpeg),
        2 => Some(ImageKind::Tiff),
        3 => Some(ImageKind::Png),
        _ => None,
    }
}

fn error_code_from_str(s: &str) -> ErrorCode {
    ErrorCode::ALL
        .iter()
        .copied()
        .find(|c| c.as_str() == s)
        .unwrap_or(ErrorCode::DecodeCorrupt)
}

fn wait_for_ready_magic(r: &mut impl Read) -> io::Result<()> {
    let mut window = Vec::with_capacity(READY_MAGIC.len());
    let mut byte = [0u8; 1];
    for _ in 0..MAX_PREAMBLE_BYTES {
        r.read_exact(&mut byte)?;
        if window.len() == READY_MAGIC.len() {
            window.remove(0);
        }
        window.push(byte[0]);
        if window.as_slice() == READY_MAGIC {
            return Ok(());
        }
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidData,
        "decoder ready magic not found",
    ))
}

fn read_u32(r: &mut impl Read) -> io::Result<u32> {
    let mut b = [0u8; 4];
    r.read_exact(&mut b)?;
    Ok(u32::from_le_bytes(b))
}

fn read_u16(r: &mut impl Read) -> io::Result<u16> {
    let mut b = [0u8; 2];
    r.read_exact(&mut b)?;
    Ok(u16::from_le_bytes(b))
}

fn read_u8(r: &mut impl Read) -> io::Result<u8> {
    let mut b = [0u8; 1];
    r.read_exact(&mut b)?;
    Ok(b[0])
}

fn write_ok_response(w: &mut impl Write, t: &GeneratedThumbs) -> io::Result<()> {
    w.write_all(&[STATUS_OK, t.origin.to_wire(), t.orientation])?;
    w.write_all(&t.source_width.to_le_bytes())?;
    w.write_all(&t.source_height.to_le_bytes())?;
    for thumb in [&t.small, &t.large] {
        let len = u32::try_from(thumb.jpeg.len())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "thumb too big"))?;
        w.write_all(&thumb.width.to_le_bytes())?;
        w.write_all(&thumb.height.to_le_bytes())?;
        w.write_all(&len.to_le_bytes())?;
        w.write_all(&thumb.jpeg)?;
    }
    Ok(())
}

fn write_error_response(w: &mut impl Write, err: &ThumbSourceError) -> io::Result<()> {
    match err {
        ThumbSourceError::NoEmbeddedPreview => w.write_all(&[STATUS_NO_EMBEDDED]),
        ThumbSourceError::Io(kind) => {
            let tag = match kind {
                io::ErrorKind::NotFound => 1u8,
                io::ErrorKind::PermissionDenied => 2u8,
                _ => 0u8,
            };
            w.write_all(&[STATUS_IO_ERR, tag])
        }
        other => {
            let code = other.error_code().as_str().as_bytes();
            let len = u16::try_from(code.len()).unwrap_or(0);
            w.write_all(&[STATUS_DECODE_ERR])?;
            w.write_all(&len.to_le_bytes())?;
            w.write_all(&code[..usize::from(len)])
        }
    }
}

fn read_response(r: &mut impl Read) -> io::Result<Result<GeneratedThumbs, ThumbSourceError>> {
    match read_u8(r)? {
        STATUS_OK => {
            let origin = ThumbOrigin::from_wire(read_u8(r)?)
                .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "bad origin"))?;
            let orientation = read_u8(r)?;
            let source_width = read_u32(r)?;
            let source_height = read_u32(r)?;
            let small = read_encoded_thumb(r)?;
            let large = read_encoded_thumb(r)?;
            Ok(Ok(GeneratedThumbs {
                small,
                large,
                source_width,
                source_height,
                orientation,
                origin,
            }))
        }
        STATUS_NO_EMBEDDED => Ok(Err(ThumbSourceError::NoEmbeddedPreview)),
        STATUS_DECODE_ERR => {
            let len = usize::from(read_u16(r)?);
            let mut buf = vec![0u8; len];
            r.read_exact(&mut buf)?;
            let code =
                std::str::from_utf8(&buf).map_or(ErrorCode::DecodeCorrupt, error_code_from_str);
            Ok(Err(ThumbSourceError::Decode(code)))
        }
        STATUS_IO_ERR => {
            let kind = match read_u8(r)? {
                1 => io::ErrorKind::NotFound,
                2 => io::ErrorKind::PermissionDenied,
                _ => io::ErrorKind::Other,
            };
            Ok(Err(ThumbSourceError::Io(kind)))
        }
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "unknown decoder status",
        )),
    }
}

fn read_encoded_thumb(r: &mut impl Read) -> io::Result<EncodedThumb> {
    let width = read_u32(r)?;
    let height = read_u32(r)?;
    let len = read_u32(r)? as usize;
    if len > MAX_FRAME_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "thumb frame too large",
        ));
    }
    let mut jpeg = vec![0u8; len];
    r.read_exact(&mut jpeg)?;
    Ok(EncodedThumb {
        jpeg,
        width,
        height,
    })
}
