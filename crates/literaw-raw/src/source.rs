//! Read-only RAW file source (mmap or buffered), long-path normalization, and magic byte sniffing.

use std::borrow::Cow;
use std::fmt::Write as _;
use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use tokio_util::sync::CancellationToken;

/// Chunk size when buffering from network/removable/cloud storage (plan §2.2).
const BUFFERED_CHUNK_BYTES: usize = 4 * 1024 * 1024;
/// Header bytes inspected by [`sniff`].
const SNIFF_BYTES: usize = 64;
/// Head/tail window size for [`fast_hash`] (REQ-P01-16).
const FAST_HASH_WINDOW: usize = 64 * 1024;
/// Threshold above which Windows paths receive the `\\?\` extended-length prefix (plan §2.2).
const WINDOWS_LONG_PATH_THRESHOLD: usize = 240;

/// Detected by magic bytes, never by extension (TC-INT-RAW-017, TC-UNIT-RAW-014).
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

impl FileKind {
    /// Returns `true` when the magic bytes identify a known non-RAW image format.
    #[must_use]
    pub const fn is_non_raw(self) -> bool {
        matches!(self, Self::Jpeg | Self::Png | Self::Heif | Self::Webp)
    }
}

/// Controlled decode / source failure (REQ-P01-08).
#[derive(Debug, thiserror::Error)]
pub enum RawError {
    #[error("not found")]
    NotFound,
    #[error("permission denied")]
    Permission,
    #[error("io: {kind:?}")]
    Io { kind: ErrorKind },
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

/// `blake3(first 64 KiB || last 64 KiB || len u64 LE)` -> `"b3:<32 lowercase hex>"` (REQ-P01-16).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FastHash(pub String);

/// Resource bounds for opening and decoding a RAW file (REQ-P01-10).
#[derive(Debug, Clone)]
pub struct DecodeLimits {
    pub max_pixels: u64,
    pub max_edge: u32,
    pub max_mem_mb: u32,
    pub max_file_bytes: u64,
    pub max_time: Duration,
    pub max_meta_bytes: u32,
}

impl Default for DecodeLimits {
    fn default() -> Self {
        Self {
            max_pixels: 250_000_000,
            max_edge: 32_768,
            max_mem_mb: 2048,
            max_file_bytes: 1 << 30,
            max_time: Duration::from_secs(20),
            max_meta_bytes: 2 << 20,
        }
    }
}

/// Metadata collected when opening a [`RawSource`].
#[derive(Debug, Clone)]
pub struct SourceInfo {
    pub len: u64,
    pub detected: FileKind,
    pub fast_hash: FastHash,
    /// Lowercase file extension without leading dot (no filename — avoids PII).
    pub ext: String,
}

/// Strategy for loading a file from disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadStrategy {
    /// Automatically choose `Mapped` on local fixed drives and `Buffered` on remote/removable/cloud.
    Auto,
    /// Force read-only memory map.
    ForceMmap,
    /// Force chunked heap read.
    ForceBuffered,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StorageClass {
    LocalFixed,
    RemoteOrRemovable,
}

/// Read-only bytes backing a RAW image (REQ-P01-12/13/14).
pub enum RawSource {
    /// Local fixed drive — read-only memory map.
    Mapped {
        map: memmap2::Mmap,
        info: SourceInfo,
    },
    /// Network / removable / cloud placeholder — buffered in heap memory.
    Buffered { bytes: Arc<[u8]>, info: SourceInfo },
    /// In-memory buffer (tests, fuzzing).
    Memory { bytes: Arc<[u8]>, info: SourceInfo },
}

impl RawSource {
    /// Opens a file strictly read-only, choosing memory-map on local fixed drives and chunked heap
    /// buffering on remote, removable, or cloud-placeholder storage.
    ///
    /// # Errors
    /// Returns [`RawError`] if the path is missing/inaccessible, empty, exceeds
    /// `limits.max_file_bytes`, is cancelled, or sniffs as a non-RAW image format.
    pub fn open(
        path: &Path,
        limits: &DecodeLimits,
        cancel: &CancellationToken,
    ) -> Result<Self, RawError> {
        Self::open_with_strategy(path, limits, cancel, ReadStrategy::Auto)
    }

    /// Opens a file strictly read-only using an explicit [`ReadStrategy`].
    ///
    /// # Errors
    /// Returns [`RawError`] on I/O failure, size/empty violation, cancellation, or non-RAW format.
    pub fn open_with_strategy(
        path: &Path,
        limits: &DecodeLimits,
        cancel: &CancellationToken,
        strategy: ReadStrategy,
    ) -> Result<Self, RawError> {
        if cancel.is_cancelled() {
            return Err(RawError::Cancelled);
        }

        let open_path = prepare_open_path(path);
        let file = open_read_only(&open_path)?;
        let meta = file.metadata().map_err(|e| map_io_err(&e))?;
        let len = meta.len();

        if len == 0 {
            return Err(RawError::Corrupt {
                reason: "empty",
                partial: false,
            });
        }
        if len > limits.max_file_bytes {
            return Err(RawError::Limit { kind: "file" });
        }

        let ext = extract_ext(path);
        let use_mmap = match strategy {
            ReadStrategy::Auto => {
                detect_storage_class(&file, &open_path, &meta) == StorageClass::LocalFixed
            }
            ReadStrategy::ForceMmap => true,
            ReadStrategy::ForceBuffered => false,
        };

        if use_mmap {
            load_mapped(&file, len, ext, cancel)
        } else {
            load_buffered(file, len, ext, cancel)
        }
    }

    /// Wraps an in-memory byte buffer (for tests and fuzzing).
    ///
    /// # Errors
    /// Returns [`RawError::Corrupt`] if `bytes` is empty, or [`RawError::NotRaw`] if the magic
    /// header identifies a known non-RAW image format.
    pub fn from_bytes(bytes: Arc<[u8]>, ext_hint: &str) -> Result<Self, RawError> {
        if bytes.is_empty() {
            return Err(RawError::Corrupt {
                reason: "empty",
                partial: false,
            });
        }

        let header = &bytes[..bytes.len().min(SNIFF_BYTES)];
        let detected = sniff(header);
        if detected.is_non_raw() {
            return Err(RawError::NotRaw { detected });
        }

        let info = SourceInfo {
            len: bytes.len() as u64,
            detected,
            fast_hash: fast_hash(&bytes),
            ext: normalize_ext(ext_hint),
        };
        Ok(Self::Memory { bytes, info })
    }

    /// Returns the underlying read-only byte slice.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        match self {
            Self::Mapped { map, .. } => map,
            Self::Buffered { bytes, .. } | Self::Memory { bytes, .. } => bytes,
        }
    }

    /// Returns metadata collected when the source was opened.
    #[must_use]
    pub const fn info(&self) -> &SourceInfo {
        match self {
            Self::Mapped { info, .. } | Self::Buffered { info, .. } | Self::Memory { info, .. } => {
                info
            }
        }
    }

    /// Returns `true` if backed by a read-only memory map.
    #[must_use]
    pub const fn is_mapped(&self) -> bool {
        matches!(self, Self::Mapped { .. })
    }

    /// Returns `true` if backed by a heap-buffered copy.
    #[must_use]
    pub const fn is_buffered(&self) -> bool {
        matches!(self, Self::Buffered { .. })
    }
}

fn load_mapped(
    file: &File,
    len: u64,
    ext: String,
    cancel: &CancellationToken,
) -> Result<RawSource, RawError> {
    if cancel.is_cancelled() {
        return Err(RawError::Cancelled);
    }

    // SAFETY: `file` was opened read-only (`OpenOptions::new().read(true)`) on a local fixed
    // drive (or explicitly requested via `ForceMmap`). On Windows, `FILE_SHARE_READ |
    // FILE_SHARE_DELETE` prevents concurrent truncation while the handle is open. The mapping is
    // strictly read-only and never mutated through `RawSource`.
    let map = unsafe { memmap2::Mmap::map(file) }.map_err(|e| map_io_err(&e))?;
    let header = &map[..map.len().min(SNIFF_BYTES)];
    let detected = sniff(header);
    if detected.is_non_raw() {
        return Err(RawError::NotRaw { detected });
    }

    let info = SourceInfo {
        len,
        detected,
        fast_hash: fast_hash(&map),
        ext,
    };
    Ok(RawSource::Mapped { map, info })
}

fn load_buffered(
    mut file: File,
    len: u64,
    ext: String,
    cancel: &CancellationToken,
) -> Result<RawSource, RawError> {
    let cap = usize::try_from(len).map_err(|_| RawError::Limit { kind: "file" })?;
    let mut buf = Vec::new();
    buf.try_reserve_exact(cap).map_err(|_| RawError::Oom)?;

    let mut chunk = vec![0u8; BUFFERED_CHUNK_BYTES.min(cap).max(1)];
    let mut detected = None;

    loop {
        if cancel.is_cancelled() {
            return Err(RawError::Cancelled);
        }

        let n = file.read(&mut chunk).map_err(|e| map_io_err(&e))?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);

        // Sniff as soon as we have enough header bytes so renamed non-RAW files on slow shares
        // fail fast without reading the entire payload.
        if detected.is_none() && (buf.len() >= SNIFF_BYTES || buf.len() >= cap) {
            let kind = sniff(&buf[..buf.len().min(SNIFF_BYTES)]);
            if kind.is_non_raw() {
                return Err(RawError::NotRaw { detected: kind });
            }
            detected = Some(kind);
        }
    }

    if buf.is_empty() {
        return Err(RawError::Corrupt {
            reason: "empty",
            partial: false,
        });
    }

    let final_detected = detected.unwrap_or_else(|| sniff(&buf[..buf.len().min(SNIFF_BYTES)]));
    if final_detected.is_non_raw() {
        return Err(RawError::NotRaw {
            detected: final_detected,
        });
    }

    let hash = fast_hash(&buf);
    let actual_len = buf.len() as u64;
    let bytes: Arc<[u8]> = Arc::from(buf);
    let info = SourceInfo {
        len: actual_len,
        detected: final_detected,
        fast_hash: hash,
        ext,
    };
    Ok(RawSource::Buffered { bytes, info })
}

fn open_read_only(path: &Path) -> Result<File, RawError> {
    let mut opts = OpenOptions::new();
    opts.read(true);

    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_READ: u32 = 0x0000_0001;
        const FILE_SHARE_DELETE: u32 = 0x0000_0004;
        opts.share_mode(FILE_SHARE_READ | FILE_SHARE_DELETE);
    }

    opts.open(path).map_err(|e| map_io_err(&e))
}

fn map_io_err(err: &std::io::Error) -> RawError {
    match err.kind() {
        ErrorKind::NotFound => RawError::NotFound,
        ErrorKind::PermissionDenied => RawError::Permission,
        kind => RawError::Io { kind },
    }
}

fn extract_ext(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .map(normalize_ext)
        .unwrap_or_default()
}

fn normalize_ext(ext: &str) -> String {
    ext.trim_start_matches('.').to_ascii_lowercase()
}

#[cfg(windows)]
fn prepare_open_path(path: &Path) -> PathBuf {
    match path.to_str() {
        Some(s) => PathBuf::from(normalize_windows_long_path(s).into_owned()),
        None => path.to_path_buf(),
    }
}

#[cfg(not(windows))]
fn prepare_open_path(path: &Path) -> PathBuf {
    path.to_path_buf()
}

/// Normalizes a Windows path > 240 chars by adding `\\?\` (or `\\?\UNC\` for UNC paths).
///
/// Short paths, already-prefixed paths (`\\?\`, `\\.\`), and relative paths are returned as-is.
#[must_use]
pub fn normalize_windows_long_path(path: &str) -> Cow<'_, str> {
    if path.len() <= WINDOWS_LONG_PATH_THRESHOLD
        || path.starts_with(r"\\?\")
        || path.starts_with(r"\\.\")
    {
        return Cow::Borrowed(path);
    }

    let normalized = path.replace('/', r"\");
    if let Some(unc_tail) = normalized.strip_prefix(r"\\") {
        Cow::Owned(format!(r"\\?\UNC\{unc_tail}"))
    } else if is_windows_drive_path(&normalized) {
        Cow::Owned(format!(r"\\?\{normalized}"))
    } else {
        Cow::Borrowed(path)
    }
}

fn is_windows_drive_path(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'\\'
}

#[cfg(target_os = "linux")]
fn detect_storage_class(file: &File, _path: &Path, _meta: &std::fs::Metadata) -> StorageClass {
    use std::os::fd::AsRawFd;

    // Network, removable, FUSE, and 9p filesystem magic numbers from Linux <linux/magic.h>.
    const NFS_SUPER_MAGIC: i64 = 0x6969;
    const SMB_SUPER_MAGIC: i64 = 0x517B;
    const SMB2_MAGIC_NUMBER: i64 = 0xFE53_4D42;
    const CIFS_SUPER_MAGIC: i64 = 0xFF53_4D42;
    const FUSE_SUPER_MAGIC: i64 = 0x6573_5546;
    const V9FS_MAGIC: i64 = 0x0102_1997;
    const ISOFS_SUPER_MAGIC: i64 = 0x9660;
    const UDF_SUPER_MAGIC: i64 = 0x1501_3346;

    let mut stat = std::mem::MaybeUninit::<libc::statfs>::zeroed();
    // SAFETY: `file.as_raw_fd()` is a valid open file descriptor for the duration of this call,
    // and `stat.as_mut_ptr()` points to valid, writable memory for `libc::statfs`.
    let rc = unsafe { libc::fstatfs(file.as_raw_fd(), stat.as_mut_ptr()) };
    if rc != 0 {
        return StorageClass::RemoteOrRemovable;
    }
    // SAFETY: `libc::fstatfs` returned 0, so `stat` is initialized.
    let stat = unsafe { stat.assume_init() };
    match stat.f_type {
        NFS_SUPER_MAGIC | SMB_SUPER_MAGIC | SMB2_MAGIC_NUMBER | CIFS_SUPER_MAGIC
        | FUSE_SUPER_MAGIC | V9FS_MAGIC | ISOFS_SUPER_MAGIC | UDF_SUPER_MAGIC => {
            StorageClass::RemoteOrRemovable
        }
        _ => StorageClass::LocalFixed,
    }
}

#[cfg(windows)]
fn detect_storage_class(_file: &File, path: &Path, meta: &std::fs::Metadata) -> StorageClass {
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::fs::MetadataExt;
    use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;

    const FILE_ATTRIBUTE_OFFLINE: u32 = 0x0000_1000;
    const FILE_ATTRIBUTE_RECALL_ON_OPEN: u32 = 0x0004_0000;
    const FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;
    const DRIVE_FIXED: u32 = 3;

    let attrs = meta.file_attributes();
    if attrs
        & (FILE_ATTRIBUTE_OFFLINE
            | FILE_ATTRIBUTE_RECALL_ON_OPEN
            | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS)
        != 0
    {
        return StorageClass::RemoteOrRemovable;
    }

    let Some(root) = windows_drive_root(path) else {
        return StorageClass::RemoteOrRemovable;
    };
    let mut wide: Vec<u16> = std::ffi::OsStr::new(&root).encode_wide().collect();
    wide.push(0);

    // SAFETY: `wide` is a valid NUL-terminated UTF-16 string pointer.
    let drive_type = unsafe { GetDriveTypeW(wide.as_ptr()) };
    if drive_type == DRIVE_FIXED {
        StorageClass::LocalFixed
    } else {
        StorageClass::RemoteOrRemovable
    }
}

#[cfg(windows)]
fn windows_drive_root(path: &Path) -> Option<String> {
    let s = path.to_str()?;
    let stripped = s.strip_prefix(r"\\?\").unwrap_or(s);
    if stripped.starts_with(r"UNC\") || stripped.starts_with(r"\\") {
        return None;
    }
    let bytes = stripped.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        Some(format!("{}:\\", bytes[0] as char))
    } else {
        None
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
fn detect_storage_class(_file: &File, _path: &Path, _meta: &std::fs::Metadata) -> StorageClass {
    StorageClass::RemoteOrRemovable
}

/// Computes `blake3(first 64 KiB || last 64 KiB || len u64 LE)` -> `"b3:<32 hex>"` (REQ-P01-16).
#[must_use]
pub fn fast_hash(bytes: &[u8]) -> FastHash {
    let mut hasher = blake3::Hasher::new();
    let head_len = bytes.len().min(FAST_HASH_WINDOW);
    let tail_start = bytes.len().saturating_sub(FAST_HASH_WINDOW);
    hasher.update(&bytes[..head_len]);
    hasher.update(&bytes[tail_start..]);
    hasher.update(&(bytes.len() as u64).to_le_bytes());

    let digest = hasher.finalize();
    let mut out = String::with_capacity(3 + 32);
    out.push_str("b3:");
    for byte in &digest.as_bytes()[..16] {
        let _ = write!(out, "{byte:02x}");
    }
    FastHash(out)
}

/// Sniffs file kind from magic header bytes (never trusts file extension, TC-UNIT-RAW-014).
#[must_use]
pub fn sniff(header: &[u8]) -> FileKind {
    // Fujifilm RAF: "FUJIFILMCCD-RAW"
    if header.starts_with(b"FUJIFILMCCD-RAW") {
        return FileKind::Raf;
    }

    // PNG: 8-byte signature
    if header.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        return FileKind::Png;
    }

    // JPEG: SOI + marker introducer
    if header.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return FileKind::Jpeg;
    }

    // WebP: RIFF....WEBP
    if header.len() >= 12 && &header[0..4] == b"RIFF" && &header[8..12] == b"WEBP" {
        return FileKind::Webp;
    }

    // ISOBMFF (CR3 / HEIF / AVIF): ....ftyp<major_brand><minor_version><compat_brands...>
    if header.len() >= 12
        && &header[4..8] == b"ftyp"
        && let Some(kind) = sniff_isobmff(header)
    {
        return kind;
    }

    // Olympus / OM System ORF: IIRO / IIRS / MMOR
    if header.starts_with(b"IIRO") || header.starts_with(b"IIRS") || header.starts_with(b"MMOR") {
        return FileKind::Orf;
    }

    // Panasonic RW2: IIU\0
    if header.starts_with(b"IIU\0") {
        return FileKind::Rw2;
    }

    // TIFF / BigTIFF-based RAW (ARW, CR2, NEF, NRW, DNG, PEF, etc.)
    if header.starts_with(&[b'I', b'I', 0x2A, 0x00])
        || header.starts_with(&[b'M', b'M', 0x00, 0x2A])
        || header.starts_with(&[b'I', b'I', 0x2B, 0x00])
        || header.starts_with(&[b'M', b'M', 0x00, 0x2B])
    {
        return FileKind::TiffBasedRaw;
    }

    FileKind::Unknown
}

fn sniff_isobmff(header: &[u8]) -> Option<FileKind> {
    let major = &header[8..12];
    if major == b"crx " {
        return Some(FileKind::Cr3);
    }
    if is_heif_brand(major) {
        return Some(FileKind::Heif);
    }

    // Scan compatible brands within the ftyp box (starting at offset 16).
    let box_size = u32::from_be_bytes([header[0], header[1], header[2], header[3]]) as usize;
    let end = if box_size >= 16 {
        box_size.min(header.len())
    } else {
        header.len()
    };

    let mut is_heif = false;
    let mut offset = 16;
    while offset + 4 <= end {
        let brand = &header[offset..offset + 4];
        if brand == b"crx " {
            return Some(FileKind::Cr3);
        }
        if is_heif_brand(brand) {
            is_heif = true;
        }
        offset += 4;
    }

    is_heif.then_some(FileKind::Heif)
}

fn is_heif_brand(brand: &[u8]) -> bool {
    matches!(
        brand,
        b"heic"
            | b"heix"
            | b"hevc"
            | b"hevx"
            | b"heim"
            | b"heis"
            | b"mif1"
            | b"msf1"
            | b"avif"
            | b"avis"
    )
}
