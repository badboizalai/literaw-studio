// Hợp đồng — SPEC-P11 (Approved, CHG-0020). Vị trí: crates/literaw-core/src/{pyramid,viewport,tiles,export}/ (không có crate literaw-pipeline).
// Dùng kiểu của SPEC-P02 (`RenderRequest`, `Quality`, `Roi`, `NodeExec`, `CancellationToken`) và SPEC-F02 (`PreviewSink`, `FrameHandle`).
// Không panic trong code sản phẩm; lỗi qua `PyrError` → ErrorCode F04 ở biên IPC.

use literaw_core::graph::{Quality, RenderRequest, Roi};       // SPEC-P02 contracts/graph_types.rs; `Roi` đã merge ở literaw_core::graph
use tokio_util::sync::CancellationToken;                       // như SPEC-P02 graph_types.rs

pub type SessionId = String; // như SPEC-P02 `RenderRequest.session_id` và IPC F04 (`sessionId: string`)
pub type ParamsVersion = u32; // như SPEC-P02 `RenderRequest.rev` và F04 `ParamsVersion.params_version`
pub type Level = u8; // 0..=4

/// Pyramid của một session (REQ-P11-01). L0 chỉ có theo tile.
pub trait PreviewPyramid: Send {
    fn dims(&self, level: Level) -> (u32, u32);               // ceil(w/2^k), ceil(h/2^k)
    fn has_level(&self, level: Level) -> bool;
    /// Dựng L1..L4 từ texture demosaic half/full; trung bình 2×2 trong linear.
    fn build_from(&mut self, src_level: Level, src: &GpuTexture) -> Result<(), PyrError>;
    /// Tile L0 (512²) theo yêu cầu; dùng LRU `TileCache`.
    fn l0_tile(&mut self, key: TileKey) -> Option<&GpuTexture>;
    fn resident_bytes(&self) -> u64;
    fn trim(&mut self, keep_from: Level);                     // bậc suy giảm (REQ-P11-11)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewQuality { Auto, Low, Medium, High }           // settings performance.preview_quality (FR-178)

/// REQ-P11-06. Thuần, không I/O — test bảng TC-UNIT-PIPE-005/TC-UNIT-PYR-002.
pub struct LevelInput {
    pub image_w: u32, pub image_h: u32,        // sau crop
    pub canvas_css_w: f32, pub canvas_css_h: f32,
    pub dpr: f32,
    pub zoom: f32,                             // 1.0 = 100 % pixel thiết bị; fit tính trước
    pub quality: Quality,                      // Interactive | Settled | Export
    pub pref: PreviewQuality,
    pub tier: GpuTier,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GpuTier { A, B, C }
pub enum LevelChoice { Pyramid(Level), L0Tiles }               // zoom ≥ 100 % → L0Tiles
pub fn select_level(i: &LevelInput) -> LevelChoice { unimplemented!() }

/// Khóa tile L0 trên lưới cố định (REQ-P11-07).
#[derive(Clone, Hash, PartialEq, Eq, Debug)]
pub struct TileKey { pub session: SessionId, pub tx: u32, pub ty: u32, pub size: u16, pub params_version: ParamsVersion }

pub trait ViewportRenderer {
    /// Từ `dev_set_viewport` → danh sách tile cần render, sắp từ tâm ra; tile đã cache bỏ qua.
    fn plan(&mut self, vp: Viewport) -> Vec<TileKey>;
    fn invalidate_offscreen(&mut self, params_version: ParamsVersion);  // REQ-P11-09: đánh dấu cũ, render khi vào lại
    fn cached_tiles(&self) -> usize;                          // ≤ 64
}
#[derive(Clone, Copy, Debug)]
pub struct Viewport { pub x: f32, pub y: f32, pub w: f32, pub h: f32, pub zoom: f32, pub canvas_px_w: u32, pub canvas_px_h: u32, pub quality: Quality }

/// REQ-P11-14. Thuần — proptest TC-UNIT-PYR-005.
#[derive(Clone, Copy, Debug)]
pub struct TilePlan { pub tile: u32, pub halo: u32, pub cols: u32, pub rows: u32 }
#[derive(Clone, Copy, Debug)]
pub struct Tile { pub core: Roi, pub with_halo: Roi, pub band: u32 }
pub fn plan_tiles(w: u32, h: u32, tile: u32, halo_needed: u32) -> (TilePlan, Vec<Tile>) { unimplemented!() } // halo = roundup16

/// Pass toàn cục 1/8 res (REQ-P11-15) — dùng chung preview và export, cache theo params_hash section global.
pub trait GlobalPasses {
    fn compute(&mut self, req: &RenderRequest, eighth_res: &GpuTexture) -> Result<GlobalData, PyrError>;
}
pub struct GlobalData { pub key: [u8; 32], pub textures: Vec<GpuTexture>, pub stats: Vec<f32> }

/// Giao diện với P12 (REQ-P11-16): nhận dải hàng **ở độ phân giải đầu ra**, đã qua N17 (resample gộp crop + resize đầu ra),
/// N18 (đích màu, lượng tử 8/16-bit, P04) và N19 (output sharpening, thuật toán do P12 cung cấp) — tile được lập trong không gian đầu ra.
pub trait RowSink: Send {
    fn begin(&mut self, info: RowInfo) -> Result<(), SinkErr>;
    /// `rows`: `height` hàng liên tiếp bắt đầu từ `y0`, đúng thứ tự trên→dưới, mỗi hàng đúng 1 lần.
    fn push_band(&mut self, y0: u32, height: u32, rows: &[u8]) -> Result<(), SinkErr>;
    fn restart(&mut self) -> Result<(), SinkErr>;             // device lost → làm lại từ đầu (REQ-P11-21)
    fn finish(&mut self) -> Result<(), SinkErr>;
    fn abort(&mut self);                                       // hủy / lỗi — xóa tệp tạm (P12)
}
#[derive(Clone, Copy, Debug)]
pub struct RowInfo { pub width: u32, pub height: u32, pub channels: u8 /* 3 */, pub bits: u8 /* 8|16, interleaved RGB, little-endian cho 16-bit */ }
#[derive(Debug, thiserror::Error)]
pub enum SinkErr { #[error("disk")] Disk, #[error("permission")] Permission, #[error("io: {0}")] Io(String) }

pub trait TileExporter {
    /// 3 giai đoạn upload‖compute‖readback (REQ-P11-16), kiểm `cancel` ở biên tile (REQ-P11-20).
    fn export(&mut self, req: ExportRender, sink: &mut dyn RowSink, cancel: &CancellationToken, progress: &dyn Fn(u32, u32)) -> Result<ExportStats, PyrError>;
}
pub struct ExportRender { pub session: SessionId, pub params_version: ParamsVersion, pub out_w: u32, pub out_h: u32 /* sau resize P12 */, pub resample: Resample, pub output: OutputStage, pub row_format: RowInfo, pub tile_hint: Option<u32> }
pub enum Resample { Lanczos3, Mitchell }                     // P12 chọn; áp trong N17 ở linear (DEC-046)
pub struct OutputStage { pub target_json: Vec<u8> /* P04 OutputTarget */, pub sharpen_json: Option<Vec<u8>> /* P12 OutputSharpen, None = tắt */, pub sharpen_halo_px: u32 }
pub struct ExportStats { pub tiles: u32, pub render_ms: u32, pub vram_peak: u64, pub ram_peak_extra: u64, pub restarts: u8 }

/// REQ-P11-24 — U02 thumbnail "đã chỉnh".
pub trait ThumbnailRenderer {
    fn render_thumbnail(&self, image_id: &str, edge: u32, params_json: &[u8], cancel: &CancellationToken) -> Result<Rgba8Image, PyrError>;
}
pub struct Rgba8Image { pub w: u32, pub h: u32, pub data: Vec<u8> }

pub struct GpuTexture; // wgpu::Texture + view (đặc tả ở F02/P02)

#[derive(Debug, thiserror::Error)]
pub enum PyrError {
    #[error("cancelled")] Cancelled,                 // → E_CANCELLED
    #[error("oom")] OutOfMemory,                    // sau thang suy giảm vẫn lỗi → E_OOM
    #[error("device lost")] DeviceLost,             // → khôi phục; chỉ lên UI nếu khôi phục thất bại: E_GPU_DEVICE_LOST
    #[error("sink: {0}")] Sink(#[from] SinkErr),    // → E_EXPORT_DISK / E_PERMISSION
    #[error("decode")] Decode,                      // → E_DECODE_* từ P01
}
