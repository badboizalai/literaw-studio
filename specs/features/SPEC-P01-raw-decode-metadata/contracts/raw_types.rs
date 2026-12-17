//! SPEC-P01 — Phác thảo kiểu Rust (hợp đồng). Status: Draft.
//! Vị trí: trait + kiểu dữ liệu ở `crates/literaw-core/src/raw.rs` (không phụ thuộc FFI);
//! backend LibRaw ở `crates/literaw-raw` (phụ thuộc `literaw-raw-sys`, SPEC-F01).
//! Kiểu có `specta::Type` được xuất sang TS qua tauri-specta (SPEC-F04); tên trường camelCase.

use std::{path::Path, sync::Arc, time::Duration};
use serde::{Deserialize, Serialize};
use specta::Type;
use tokio_util::sync::CancellationToken;

// ───────────────────────────── Trait ─────────────────────────────

/// Backend giải mã RAW (ADR-004). Một instance có thể dùng ở nhiều luồng;
/// mỗi lời gọi tự tạo handle LibRaw riêng (REQ-P01-15).
pub trait RawDecoder: Send + Sync {
    /// Tên backend: "libraw" | "rawler" (dev).
    fn name(&self) -> &'static str;
    /// Phiên bản thư viện (vd. "LibRaw 0.21.4 @ <sha>").
    fn version(&self) -> String;
    /// Decode đầy đủ mosaic + màu + meta (REQ-P01-01/02/06).
    fn decode(&self, src: &RawSource, opts: &DecodeOptions, cancel: &CancellationToken)
        -> Result<RawImage, RawError>;
    /// Chỉ metadata (không unpack), ≤ 15 ms p95.
    fn metadata(&self, src: &RawSource, limits: &DecodeLimits) -> Result<ImageMeta, RawError>;
    /// Preview nhúng; Ok(None) nếu không có/không hợp lệ (REQ-P01-04/05).
    fn embedded_preview(&self, src: &RawSource, max_edge: u32, limits: &DecodeLimits)
        -> Result<Option<EmbeddedPreview>, RawError>;
}

// ───────────────────────────── Nguồn ─────────────────────────────

/// Bytes tệp, chỉ đọc (REQ-P01-12/13/14).
pub enum RawSource {
    /// Ổ cục bộ cố định — memory-map chỉ đọc (memmap2).
    Mapped { map: memmap2::Mmap, info: SourceInfo },
    /// Ổ mạng/tháo rời/placeholder đám mây — đọc toàn bộ vào heap.
    Buffered { bytes: Arc<[u8]>, info: SourceInfo },
    /// Bộ nhớ (test, fuzz).
    Memory { bytes: Arc<[u8]>, info: SourceInfo },
}

#[derive(Debug, Clone)]
pub struct SourceInfo {
    pub len: u64,
    pub detected: FileKind,
    pub fast_hash: FastHash,
    /// Đuôi tệp viết thường (không chứa tên tệp — tránh lộ PII).
    pub ext: String,
}

impl RawSource {
    /// Mở chỉ-đọc (`share_mode = READ|DELETE`), tự thêm `\\?\` khi cần; chọn Mapped/Buffered theo loại ổ.
    pub fn open(path: &Path, limits: &DecodeLimits, cancel: &CancellationToken) -> Result<Self, RawError> { unimplemented!() }
    pub fn from_bytes(bytes: Arc<[u8]>, ext_hint: &str) -> Result<Self, RawError> { unimplemented!() }
    pub fn as_bytes(&self) -> &[u8] { unimplemented!() }
}

/// Nhận diện bằng magic bytes (không tin đuôi tệp) — TC-INT-RAW-017.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum FileKind { TiffBasedRaw, Raf, Cr3, Orf, Rw2, Dng, Jpeg, Png, Heif, Webp, Tiff, Unknown }

/// blake3(64 KiB đầu ‖ 64 KiB cuối ‖ len u64 LE) → 128 bit đầu, "b3:<hex>" (REQ-P01-16).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, Type)]
#[serde(transparent)]
pub struct FastHash(pub String); // "b3:" + 32 hex thường (06_DATA_MODEL §1)

pub fn fast_hash(bytes: &[u8]) -> FastHash { unimplemented!() }
/// Phiên bản đọc từ đĩa (không đọc toàn tệp): seek đầu/cuối.
pub fn fast_hash_file(path: &Path) -> std::io::Result<FastHash> { unimplemented!() }

// ───────────────────────────── Tùy chọn & giới hạn ─────────────────────────────

#[derive(Debug, Clone)]
pub struct DecodeOptions {
    pub limits: DecodeLimits,
    /// Đọc thêm metadata đầy đủ (EXIF/IPTC/XMP). Mặc định true.
    pub with_meta: bool,
}

#[derive(Debug, Clone)]
pub struct DecodeLimits {
    pub max_pixels: u64,      // 250_000_000
    pub max_edge: u32,        // 32_768
    pub max_mem_mb: u32,      // min(2048, 0.4 * RAM)
    pub max_file_bytes: u64,  // 1 GiB
    pub max_time: Duration,   // 20 s
    pub max_meta_bytes: u32,  // 2 MiB (IPTC + XMP tổng)
}
impl Default for DecodeLimits { fn default() -> Self { unimplemented!() } }

// ───────────────────────────── Kết quả decode ─────────────────────────────

/// Đầu ra node N00 — đầu vào N01/P03 (REQ-P01-02).
#[derive(Debug, Clone)]
pub struct RawImage {
    /// Mosaic 1 kênh u16, vùng active, hàng liền (stride = width).
    pub mosaic: Arc<[u16]>,
    pub width: u32,
    pub height: u32,
    pub bits_per_sample: u8,     // 12/14/16 (thông tin)
    pub cfa: Cfa,
    /// DNG LinearRaw (đã demosaic): 3 kênh xen kẽ RGB, len = 3·w·h; khi Some thì `cfa == Cfa::None`
    /// và `mosaic` rỗng; P03 bỏ qua N04, N01 chuẩn hóa 3 kênh (Q-P03-04, REQ-P01-21).
    pub linear: Option<Arc<[u16]>>,
    pub color: ColorData,
    /// EXIF orientation 1..=8 (từ LibRaw `sizes.flip`, TC-UNIT-RAW-001).
    pub orientation: u8,
    /// Cờ: LibRaw báo data error nhưng unpack vẫn xong (ảnh có thể có sọc).
    pub partial: bool,
    pub meta: Option<ImageMeta>,
    pub decoder: &'static str,   // "libraw"
}

/// Mẫu CFA tại gốc (0,0) của vùng active. Màu: 0=R, 1=G, 2=B.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cfa {
    Bayer([[u8; 2]; 2]),
    XTrans([[u8; 6]; 6]),
    /// Không có CFA — chỉ đi với `RawImage.linear = Some` (DNG LinearRaw, Q-P03-04).
    None,
}
impl Cfa {
    pub fn period(&self) -> usize { match self { Cfa::Bayer(_) => 2, Cfa::XTrans(_) => 6, Cfa::None => 1 } }
    /// Tuần hoàn: color_at(r, c) == color_at(r + period, c) (proptest TC-UNIT-RAW-005).
    pub fn color_at(&self, row: u32, col: u32) -> u8 { unimplemented!() }
    /// Dịch pha khi crop mosaic (P03/P11 tile): shift(a).shift(b) == shift(a+b).
    pub fn shifted(&self, dy: u32, dx: u32) -> Cfa { unimplemented!() }
    /// Mô tả chuẩn cho sidecar/log: "RGGB", "BGGR", ... hoặc "XTRANS:<36 ký tự>".
    pub fn descriptor(&self) -> String { unimplemented!() }
}

#[derive(Debug, Clone)]
pub struct ColorData {
    /// Black theo vị trí CFA: len = period² (4 cho Bayer, 36 cho X-Trans).
    pub black_per_cfa: Vec<f32>,
    pub white: f32,
    /// cam_mul / cam_mul[G]; fallback pre_mul. [R, G, B].
    pub wb_as_shot: [f32; 3],
    /// Ma trận XYZ(D65) → camera (LibRaw `cam_xyz`, 3×3). P04 nghịch đảo.
    pub cam_xyz: [[f32; 3]; 3],
    pub dng: Option<DngColor>,
    pub baseline_exposure_ev: f32, // 0.0 nếu không có
}
// Ghi chú: các tag DNG bổ sung (Q-P04-0x, REQ-P01-21) nằm trong `DngColor` bên dưới.

#[derive(Debug, Clone)]
pub struct DngColor {
    pub illuminants: [u16; 2],                   // EXIF LightSource (vd. 17=StdA, 21=D65)
    pub color_matrix: [Option<[[f32; 3]; 3]>; 2],
    pub forward_matrix: [Option<[[f32; 3]; 3]>; 2],
    pub as_shot_neutral: Option<[f32; 3]>,
    /// DNG AnalogBalance (mặc định 1,1,1 nếu thiếu).
    pub analog_balance: Option<[f32; 3]>,
    /// DNG CameraCalibration1/2 (3×3, nhân vào ColorMatrix trước khi nội suy theo illuminant).
    pub camera_calibration: [Option<[[f32; 3]; 3]>; 2],
    /// DNG ProfileHueSatMap1/2 (bảng HSV hue×sat×val + dims); không dùng ở camera_matrix mặc định.
    pub profile_hue_sat_map: [Option<HueSatMap>; 2],
    /// DNG BaselineExposureOffset (EV, mặc định 0; tách khỏi `baseline_exposure_ev`).
    pub baseline_exposure_offset: Option<f32>,
}

#[derive(Debug, Clone)]
pub struct HueSatMap {
    pub hue_divs: u32, pub sat_divs: u32, pub val_divs: u32,
    /// (hue_shift_deg, sat_scale, val_scale) × dims, thứ tự val→hue→sat theo DNG spec.
    pub data: Arc<[[f32; 3]]>,
}

// ───────────────────────────── Preview nhúng ─────────────────────────────

#[derive(Debug, Clone)]
pub struct EmbeddedPreview {
    /// Bytes JPEG gốc (không decode lại) — hoặc JPEG q90 nếu nguồn là bitmap.
    pub jpeg: Arc<[u8]>,
    pub width: u32,
    pub height: u32,
    /// EXIF orientation cần áp khi hiển thị (đã tính ngoại lệ theo hãng).
    pub orientation: u8,
    pub reencoded: bool,
}

// ───────────────────────────── Metadata (xuất TS) ─────────────────────────────
// Đồng bộ với contracts/raw-meta.schema.json (TC-UNIT-RAW-003 kiểm schema ↔ serde).

#[derive(Debug, Clone, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ImageMeta {
    pub format: FileKind,
    pub make: String,
    pub model: String,
    pub lens: Option<LensInfo>,
    pub exposure: ExposureInfo,
    pub captured_at: Option<CaptureTime>,
    pub gps: Option<GpsInfo>,
    pub dims: Dims,
    pub orientation: u8,
    pub artist: Option<String>,
    pub copyright: Option<String>,
    pub iptc: Option<IptcInfo>,
    pub rating: Option<i8>,          // -1 (reject) .. 5
    pub label: Option<String>,       // XMP xmp:Label
    pub fuji: Option<FujiInfo>,
    /// Serial thân máy/ống kính — chỉ hiện khi người dùng bật; không log (Q-P01-08).
    pub serials: Option<Serials>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LensInfo { pub make: Option<String>, pub model: Option<String>,
                      pub min_focal_mm: Option<f32>, pub max_focal_mm: Option<f32>,
                      pub max_aperture_at_min_focal: Option<f32> }

#[derive(Debug, Clone, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ExposureInfo {
    pub iso: Option<u32>,
    /// Phân số "1/250" hoặc "2.5" (giây) để hiển thị đúng.
    pub shutter: Option<Rational>,
    pub f_number: Option<f32>,
    pub focal_mm: Option<f32>,
    pub focal_35mm: Option<u32>,
    pub bias_ev: Option<f32>,
    pub metering: Option<String>,    // id ổn định: "matrix"|"center"|"spot"|...
    pub flash_fired: Option<bool>,
    pub wb_mode: Option<String>,     // "auto"|"manual"
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, Type)]
pub struct Rational { pub num: u32, pub den: u32 }

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct CaptureTime {
    /// "YYYY-MM-DDTHH:MM:SS[.fff]" (thời gian địa phương của máy ảnh)
    pub local: String,
    /// "+07:00" nếu có OffsetTimeOriginal; None → tzAssumed = true (REQ-P01-07)
    pub offset: Option<String>,
    pub tz_assumed: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct GpsInfo { pub lat: f64, pub lon: f64, pub alt_m: Option<f32> }

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Dims { pub raw_width: u32, pub raw_height: u32, pub width: u32, pub height: u32 }

#[derive(Debug, Clone, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct IptcInfo { pub caption: Option<String>, pub keywords: Vec<String>, pub city: Option<String>,
                      pub country: Option<String>, pub creator: Option<String> }

#[derive(Debug, Clone, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct FujiInfo { pub dynamic_range: Option<u16> /* 100|200|400 */, pub film_simulation: Option<String> }

#[derive(Debug, Clone, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Serials { pub body: Option<String>, pub lens: Option<String> }

// ───────────────────────────── Lỗi ─────────────────────────────

#[derive(Debug, thiserror::Error)]
pub enum RawError {
    #[error("not found")]                         NotFound,
    #[error("permission denied")]                 Permission,
    #[error("io: {kind:?}")]                      Io { kind: std::io::ErrorKind },
    #[error("not a raw file ({detected:?})")]     NotRaw { detected: FileKind },
    #[error("unsupported: {make} {model} ({reason})")]
                                                  Unsupported { make: String, model: String, reason: &'static str },
    #[error("corrupt: {reason}")]                 Corrupt { reason: &'static str, partial: bool },
    #[error("truncated")]                         Truncated,
    #[error("limit: {kind}")]                     Limit { kind: &'static str /* pixels|edge|memory|file|time|meta */ },
    #[error("out of memory")]                     Oom,
    #[error("cancelled")]                         Cancelled,
    #[error("libraw internal code {code}")]       Internal { code: i32 },
}

/// Ánh xạ sang mã IPC (SPEC-F04 contracts/error-codes.json) — REQ-P01-09, TC-UNIT-RAW-004.
/// `NotRaw` → E_DECODE_UNSUPPORTED_CAMERA với params {detected} nếu không có codec non-RAW nhận (Q-P01-07).
pub fn to_error_code(e: &RawError) -> (&'static str, serde_json::Value) {
    // NotFound            -> ("E_NOT_FOUND", {})
    // Permission          -> ("E_PERMISSION", {})
    // Io{..}              -> ("E_DECODE_CORRUPT", {"io": true})          // hiển thị "không đọc được tệp"
    // NotRaw{detected}    -> ("E_DECODE_UNSUPPORTED_CAMERA", {"detected": ..})
    // Unsupported{m,m,r}  -> ("E_DECODE_UNSUPPORTED_CAMERA", {"make","model","reason"})
    // Corrupt{..}|Truncated -> ("E_DECODE_CORRUPT", {"reason"})
    // Limit{kind}         -> ("E_DECODE_LIMIT", {"kind"})
    // Oom                 -> ("E_OOM", {})
    // Cancelled           -> ("E_CANCELLED", {})
    // Internal{code}      -> ("E_UNKNOWN", {"code"})
    unimplemented!()
}

/// Mã LibRaw (libraw_const.h) → RawError (plan §2.6). `None` = không lỗi / "không có thumbnail".
pub fn from_libraw_code(code: i32, ctx: &LibRawCtx) -> Option<RawError> { unimplemented!() }
pub struct LibRawCtx { pub make: String, pub model: String, pub offset: u64, pub len: u64, pub cancelled: bool, pub timed_out: bool }

// ───────────────────────────── Backend LibRaw (crates/literaw-raw) ─────────────────────────────

pub struct LibRawDecoder { /* cấu hình mặc định; không giữ handle */ }

/// RAII: libraw_init → (open_buffer, unpack, …) → libraw_recycle → libraw_close (Drop).
/// `!Sync`; `Send` để chuyển sang luồng cpu-pool. Callback giữ con trỏ tới `CallbackCtx` ghim (Box::pin).
pub(crate) struct LibRawHandle { /* ptr: NonNull<literaw_raw_sys::libraw_data_t>, ctx: Pin<Box<CallbackCtx>> */ }
pub(crate) struct CallbackCtx { /* cancel: CancellationToken, deadline: Instant, mem_err: AtomicBool, data_err: AtomicU32 */ }
