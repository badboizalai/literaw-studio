// Hợp đồng — SPEC-P12 (Approved, CHG-0021). Vị trí: crates/literaw-io/src/export/ (settings, encoders, metadata, naming),
// crates/literaw-app/src/export/ (job, pipeline, pause, presets, estimate) và command trong crates/literaw-app/src/ipc/commands.rs (DEC-162). Rust là nguồn sự thật; JSON Schema + TS sinh bởi schemars/tauri-specta (DEC-012).
// Payload IPC camelCase. Không trường nào ra log/event chứa đường dẫn (DEC-025) — chỉ jobId/imageId.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use specta::Type;

#[derive(Serialize, Deserialize, JsonSchema, Type, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExportSettings {
    pub format: Format,
    pub color_space: ColorSpace,        // → P04 OutputTarget (TargetKind: Srgb, DisplayP3, AdobeRgbCompatible, Rec2020)
    #[serde(default = "yes")] pub embed_icc: bool,
    #[serde(default)] pub resize: ResizeSpec,
    #[serde(default)] pub sharpen: SharpenSpec,
    #[serde(default)] pub metadata: MetadataSpec,
    pub destination: Destination,
    #[serde(default = "default_template")] pub filename_template: String,   // "{original}" — filename-template.md
    #[serde(default)] pub overwrite: Overwrite,
    #[serde(default)] pub preset_id: Option<String>,   // cho token {preset}
}
fn yes() -> bool { true }
fn default_template() -> String { "{original}".into() }

#[derive(Serialize, Deserialize, JsonSchema, Type, Clone, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Format {
    Jpeg { #[schemars(range(min = 1, max = 100))] quality: u8, #[serde(default)] subsampling: Subsampling, #[serde(default)] progressive: bool },
    Tiff { bits: Bits, #[serde(default)] compression: TiffCompression },
    Png { bits: Bits },
    /// Chỉ hợp lệ khi feature `export-avif` bật và `color_space` ∈ {Srgb, DisplayP3} (REQ-P12-07, Q-P12-03).
    Avif { #[schemars(range(min = 1, max = 100))] quality: u8, bits: AvifBits },
}
#[derive(Serialize, Deserialize, JsonSchema, Type, Clone, Copy, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub enum Subsampling { #[default] Auto, S444, S422, S420 }   // auto: q ≥ 90 → 4:4:4, ngược lại 4:2:0
#[derive(Serialize, Deserialize, JsonSchema, Type, Clone, Copy, Debug, PartialEq)]
pub enum Bits { #[serde(rename = "8")] B8, #[serde(rename = "16")] B16 }
#[derive(Serialize, Deserialize, JsonSchema, Type, Clone, Copy, Debug, PartialEq)]
pub enum AvifBits { #[serde(rename = "8")] B8, #[serde(rename = "10")] B10 }
#[derive(Serialize, Deserialize, JsonSchema, Type, Clone, Copy, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub enum TiffCompression { None, #[default] Lzw, Deflate }
#[derive(Serialize, Deserialize, JsonSchema, Type, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum ColorSpace { Srgb, DisplayP3, AdobeRgb, Rec2020 }

#[derive(Serialize, Deserialize, JsonSchema, Type, Clone, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct ResizeSpec {
    #[serde(default)] pub mode: ResizeMode,
    #[serde(default)] pub allow_upscale: bool,        // BR-022
    #[serde(default = "dpi300")] #[schemars(range(min = 1, max = 2400))] pub dpi: u16,
}
fn dpi300() -> u16 { 300 }
#[derive(Serialize, Deserialize, JsonSchema, Type, Clone, Debug, PartialEq, Default)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ResizeMode {
    #[default] None,
    LongEdge { px: u32 }, ShortEdge { px: u32 },
    WidthHeight { w: u32, h: u32 },                   // vừa khung, giữ tỉ lệ
    Percent { pct: f32 },                             // (0, 400]
    Megapixels { mp: f32 },                           // (0, 400]
}
/// REQ-P12-12 — hàm thuần, test bảng TC-UNIT-EXP-003.
pub fn output_size(src_w: u32, src_h: u32, r: &ResizeSpec) -> (u32, u32) { unimplemented!() }

#[derive(Serialize, Deserialize, JsonSchema, Type, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SharpenSpec { #[serde(rename = "for")] pub for_: SharpenFor, pub amount: SharpenAmount, #[serde(default = "yes")] pub skin_protect: bool }
impl Default for SharpenSpec { fn default() -> Self { Self { for_: SharpenFor::Screen, amount: SharpenAmount::Standard, skin_protect: true } } }
#[derive(Serialize, Deserialize, JsonSchema, Type, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum SharpenFor { None, Screen, Matte, Glossy }
#[derive(Serialize, Deserialize, JsonSchema, Type, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum SharpenAmount { Low, Standard, High }
/// σ (px đầu ra) — REQ-P12-14; tham số GPU N19 (bytemuck) đặc tả ở plan §2.4.
pub const SHARPEN_SIGMA: [[f32; 3]; 3] = [[0.5, 0.6, 0.7], [1.0, 1.2, 1.4], [0.8, 1.0, 1.2]]; // Screen, Matte, Glossy × Low/Std/High

#[derive(Serialize, Deserialize, JsonSchema, Type, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MetadataSpec { pub policy: MetadataPolicy }
impl Default for MetadataSpec { fn default() -> Self { Self { policy: MetadataPolicy::AllExceptGps } } }
#[derive(Serialize, Deserialize, JsonSchema, Type, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum MetadataPolicy { All, AllExceptGps, CopyrightOnly, None }   // metadata-mapping.md

#[derive(Serialize, Deserialize, JsonSchema, Type, Clone, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Destination {
    Folder { path: String },                 // chỉ trong settings/preset cục bộ — không log
    SameAsSource,
    Subfolder { name: String },              // cạnh ảnh gốc, vd. "Xuat"
}
#[derive(Serialize, Deserialize, JsonSchema, Type, Clone, Copy, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub enum Overwrite { #[default] Rename, Skip, Ask }

/// Kiểm tra hợp lệ (REQ-P12-01): trả mọi vi phạm với `path` JSON Pointer → wire `E_INVALID_ARG`
/// (`messageKey = common.error.invalid_arg`, `params: {path, reason}` — DEC-154). Gồm `reason:"avif_color_space"` khi AVIF + AdobeRgb/Rec2020.
pub fn validate(s: &ExportSettings, avif_enabled: bool) -> Result<(), Vec<Violation>> { unimplemented!() }
pub struct Violation { pub path: String, pub reason: &'static str }

// ───────── Encoder = RowSink của P11 ─────────
// `RowSink` = trait của SPEC-P11 (`contracts/pyramid_types.rs`); đường dẫn crate theo P11 khi Approved
// (cây mã đã merge không có crate `literaw-pipeline`).
// impl RowSink for JpegEncoder / TiffEncoder / PngEncoder / AvifEncoder
pub trait Encoder: RowSink {
    fn new_temp(dest_dir: &std::path::Path, final_name: &str, s: &ExportSettings, icc: &[u8], meta: &EncodedMetadata) -> Result<Self, ExportError> where Self: Sized;
    /// Đổi tên nguyên tử (MoveFileExW MOVEFILE_REPLACE_EXISTING chỉ khi đã được phép ghi đè, ngược lại MOVEFILE_WRITE_THROUGH không thay).
    fn commit(self, allow_replace: bool) -> Result<std::path::PathBuf, ExportError>;
}
pub struct EncodedMetadata { pub exif: Option<Vec<u8>>, pub xmp: Option<Vec<u8>> }
pub trait MetadataWriter { fn build(src: &SourceMeta, out_w: u32, out_h: u32, dpi: u16, cs: ColorSpace, p: MetadataPolicy, app_version: &str) -> EncodedMetadata; }
pub struct SourceMeta; // EXIF IFD0/ExifIFD/GPS + XMP nguồn (P01)

pub trait NameGenerator {
    fn render(&self, template: &str, ctx: &NameContext) -> Result<String, Violation>;                       // filename-template.md
    fn resolve(&mut self, dir: &std::path::Path, name: &str, ext: &str, mode: Overwrite) -> Resolution;   // gồm tên đã giữ trong job
}
pub struct NameContext { pub original_stem: String, pub capture_time_ms: Option<i64>, pub mtime_ms: i64, pub seq: u32, pub camera: Option<String>, pub preset: Option<String>, pub rating: u8 }
pub enum Resolution { Use(String), Skip, Ask { candidate: String } }

// ───────── IPC (05_API §10; "mới" cần bổ sung) — `pub` command trong crates/literaw-app/src/ipc/commands.rs (DEC-162) ─────────
// exp_start {imageIds? | sessionIds?, settings: ExportSettings, paramsSnapshot?: Record<ImageId, ParamsJson /* P02 params/2 */>} -> {jobId, total}   (REQ-P12-29, CHG-008)          E_INVALID_ARG, E_EXPORT_DISK, E_PERMISSION
// exp_cancel {jobId}
// exp_estimate {imageIds, settings} -> {bytes, seconds}
// exp_preview_name {imageId, settings} -> {name}                                         // mới
// exp_pending_prompt {jobId} -> {imageId, candidateName?, reason:'conflict'|'disk'|'permission'}   // mới (DEC-049, Q-P12-08) — tên tệp chỉ qua command, không qua event
// exp_resolve_conflict {jobId, choice:'rename'|'skip'|'overwrite', applyAll:bool}        // mới
// exp_resume_after_error {jobId, action:'retry'|'changeFolder'|'cancel', folder?}         // mới (REQ-P12-18)
// exp_preset_list -> Vec<ExportPreset> ; exp_preset_save {preset} ; exp_preset_delete {id} // mới; E_PRESET_INVALID
// Events (F04 đã merge, crates/literaw-app/src/ipc/jobs.rs): job://progress{jobId, kind: JobKind::ExportSingle|ExportBatch, done, total, etaS, current: imageId},
//         job://done{summary: ExportJobSummary}, job://failed{jobId, error, imageId?}, job://cancelled{jobId},
//         job://paused{jobId, reason: JobPauseReason::Disk|Permission|Conflict} — không namespace exp://, không job://prompt (DEC-049, Q-P12-08)

#[derive(Serialize, Deserialize, JsonSchema, Type, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ExportPreset { pub id: String, pub builtin: bool, pub name_key: Option<String> /* i18n cho preset dựng sẵn */, pub name: Option<String>, pub settings: ExportSettings }

#[derive(Serialize, Type, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ExportJobSummary { pub ok: u32, pub skipped: Vec<String /* imageId */>, pub failed: Vec<FailedItem>, pub elapsed_ms: f64 }
#[derive(Serialize, Type, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct FailedItem { pub image_id: String, pub code: String /* ErrorCode F04 */ }

#[derive(Debug, thiserror::Error)]
pub enum ExportError {
    #[error("invalid settings")] Invalid(Vec<String>),   // → E_INVALID_ARG
    #[error("disk full")] Disk,                          // → E_EXPORT_DISK
    #[error("permission")] Permission,                   // → E_PERMISSION
    #[error("cancelled")] Cancelled,                     // → E_CANCELLED
    #[error("encode: {0}")] Encode(String),              // → E_UNKNOWN (log chi tiết, không đường dẫn)
    #[error("render")] Render,                           // từ P11: E_OOM / E_GPU_DEVICE_LOST / E_DECODE_*
}
