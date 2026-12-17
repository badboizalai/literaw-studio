//! SPEC-P03 — Phác thảo kiểu cho N01 (normalize) + N04 (demosaic). Status: Draft.
//! Vị trí: crates/literaw-core/src/nodes/demosaic/*.rs (CPU ref + logic), crates/literaw-gpu/src/nodes/demosaic.rs (GPU).
//! Tham số người dùng: `DevelopParams.demosaic.method` (SPEC-P02 params.schema.json) — KHÔNG thêm trường mới.

use std::sync::Arc;
use bytemuck::{Pod, Zeroable};

// Từ SPEC-P01 contracts/raw_types.rs
use literaw_raw::{Cfa, RawImage};
// Từ SPEC-P02 contracts/graph_types.rs + params_types.rs
use literaw_core::graph::{CacheEntry, ExecError, NodeExec, NodeId, NodeInput, Quality, Roi};
use literaw_core::params::{DemosaicMethod /* Auto|Rcd|Hq|Markesteijn1|Markesteijn3; alias nạp `amaze`→`hq` (Q-P03-01) */, DevelopParams, HlMode};

// ───────────────────────────── Thuật toán ─────────────────────────────

/// Thuật toán sau khi giải quyết `auto` (REQ-P03-08). Giá trị u8 ổn định — nằm trong cache key ext.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum DemosaicAlgo {
    HalfSize = 1,     // superpixel 2×2 (Bayer) / 3×3 (X-Trans)
    Rcd = 2,          // Bayer
    Hq = 3,           // Bayer, khe "hq" (Menon 2007 mặc định — Q-P03-01)
    Markesteijn1 = 4, // X-Trans
    Markesteijn3 = 5, // X-Trans
}

impl DemosaicAlgo {
    /// impl_version theo thuật toán (plan §6). Đổi thuật toán → tăng số → cache miss.
    pub const fn impl_version(self) -> u32 {
        match self { Self::HalfSize => 1, Self::Rcd => 1, Self::Hq => 1 /* HQ_MENON=1 (Menon 2007 clean-room, Q-P03-01) */, Self::Markesteijn1 => 1, Self::Markesteijn3 => 1 }
    }
    /// Halo (px tại L0) — REQ-P03-11; xác minh bằng TC-UNIT-DEMOS-003.
    pub const fn halo(self) -> u32 {
        match self { Self::HalfSize => 0, Self::Rcd => 8, Self::Hq => 16, Self::Markesteijn1 => 12, Self::Markesteijn3 => 24 }
    }
    pub const fn default_tile(self) -> u32 {
        match self { Self::HalfSize => 0 /* toàn ảnh */, Self::Rcd => 1024, Self::Hq => 1024 /* 768 Tier B/C */, Self::Markesteijn1 | Self::Markesteijn3 => 512 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CfaKind { Bayer, XTrans }

/// REQ-P03-08/09. `first_frame` = render đầu tiên sau khi mở ảnh.
/// Trả về (algo, warn_mismatch).
pub fn resolve_algo(method: DemosaicMethod, cfa: CfaKind, q: Quality, level: u8, first_frame: bool) -> (DemosaicAlgo, bool) {
    unimplemented!()
    // first_frame → HalfSize
    // Auto: Interactive | (Settled & level≥1) → Bayer:Rcd / XTrans:Mk1 ; (Settled & level==0) | Export → Bayer:Hq / XTrans:Mk3
    // Explicit không hợp CFA: Rcd↔Mk1, Hq↔Mk3, warn=true
}

// ───────────────────────────── Tile ─────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TileRect {
    pub core: Roi,          // vùng ghi ra (L0)
    pub padded: Roi,        // core ± halo, cắt theo ảnh; phần ngoài ảnh pad CFA (plan §3.1)
    pub pad: [u32; 4],      // số px pad ảo: top, right, bottom, left
    pub cfa_phase: (u8, u8),// (padded.y0 mod P, padded.x0 mod P) = Cfa::shifted
}
pub struct TilePlan { pub tiles: Vec<TileRect>, pub tile: u32, pub halo: u32 }
impl TilePlan {
    /// TC-UNIT-PIPE-004: hợp core = ảnh (hoặc ROI), không chồng; padded ⊇ core⊕halo ∩ ảnh.
    pub fn new(image_w: u32, image_h: u32, roi: Roi, tile: u32, halo: u32, cfa: &Cfa) -> Self { unimplemented!() }
}

// ───────────────────────────── Đầu ra ─────────────────────────────

/// Hợp đồng đầu ra N04 (REQ-P03-02):
/// RGBA16Float, camera-native linear (đã gỡ wb_ref), 1.0 = bão hòa cảm biến theo kênh, không kẹp trên;
/// A = clip bitmask (R=1, G=2, B=4) dạng f32 0..7.
pub struct DemosaicOutput {
    pub entry: Arc<CacheEntry>,
    pub algo: DemosaicAlgo,
    pub width: u32, pub height: u32,
    /// 1.0 cho L0; 0.5 half-size Bayer; 1/3 half-size X-Trans — P11 dùng để dựng pyramid.
    pub scale: f32,
    pub partial: bool,      // RawImage.partial (REQ-P03-16)
}

// ───────────────────────────── Node ─────────────────────────────

/// N01 — normalize (REQ-P03-01). Không tham số người dùng; dữ liệu từ RawImage.
pub struct NormalizeNode;
/// N04 — demosaic (+ giai đoạn H cuối N04 của SPEC-P05 qua trait `HighlightStage` khi hl_reconstruct ≠ off; DEC-036, REQ-P02-33…37, CHG-003).
pub struct DemosaicNode { pub raw: Arc<RawImage> }

impl NodeExec for NormalizeNode {
    fn id(&self) -> NodeId { NodeId("N01") }
    fn run_cpu(&self, _p: &DevelopParams, _i: NodeInput<'_>) -> Result<CacheEntry, ExecError> { unimplemented!() }
}
impl NodeExec for DemosaicNode {
    fn id(&self) -> NodeId { NodeId("N04") }
    /// CPU reference (rayon theo tile, kiểm cancel mỗi tile) — REQ-P03-07.
    fn run_cpu(&self, _p: &DevelopParams, _i: NodeInput<'_>) -> Result<CacheEntry, ExecError> { unimplemented!() }
    // run_gpu ở literaw-gpu: PassBuilder theo bảng kernel plan §4; OOM → giảm tile 1024→512→256 → Err(Oom) (REQ-P03-15).
}

/// Key ext (plan §6) — nối vào cache_key của P02.
/// `hl_impl_version` = `HighlightStage.impl_version` (SPEC-P05); SHALL = 0 khi `hl == HlMode::Off` (REQ-P02-35).
/// `halo` = halo thuật toán + halo giai đoạn H (0 với off/clip, ≤ 8 với opposed).
pub fn key_ext(algo: DemosaicAlgo, tile: u32, halo: u32, hl: HlMode, hl_impl_version: u32) -> [u8; 12] {
    // [algo as u8, tile lo, tile hi, halo, hl as u8 (off=0, clip=1, opposed=2), hl_impl_version (u32 LE, 4 byte), 0, 0, 0]
    unimplemented!()
}

// ───────────────────────────── CPU reference API (dùng cho golden/parity) ─────────────────────────────

/// Mosaic đã chuẩn hóa (N01) — f32, stride = width; pad ảo qua `sample()`.
pub struct NormMosaic<'a> { pub data: &'a [f32], pub width: u32, pub height: u32, pub cfa: &'a Cfa, pub wb_ref: [f32; 3] }
impl NormMosaic<'_> {
    /// Đọc với phản xạ bảo toàn pha CFA (REQ-P03-10).
    pub fn sample(&self, x: i32, y: i32) -> f32 { unimplemented!() }
}
pub fn normalize_cpu(raw: &RawImage, roi: Roi) -> Vec<f32> { unimplemented!() }
pub fn demosaic_cpu(m: &NormMosaic<'_>, algo: DemosaicAlgo, tile: &TileRect, cancel: &tokio_util::sync::CancellationToken)
    -> Result<Vec<[f32; 4]>, ExecError> { unimplemented!() }

/// Bảng offset X-Trans sinh từ ma trận CFA (plan §3.4 bước 2) — 36 pha × ≤ 8 hướng × ≤ 6 offset.
/// Upload GPU thành storage buffer `XtransTables` (demosaic_uniforms.wgsl).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct XtransTap { pub dx: i32, pub dy: i32, pub w: f32, pub same_color_step: i32 }
pub struct XtransTables { pub taps: Vec<XtransTap> /* [phase(36)][dir(8)][tap(6)] */, pub n_dirs: u32, pub halfsize_phase: (u8, u8) }
pub fn xtrans_tables(cfa: &[[u8; 6]; 6], passes: u8) -> Result<XtransTables, ExecError> { unimplemented!() }

// ───────────────────────────── Metric (crate literaw-testkit) ─────────────────────────────
pub mod metrics {
    pub fn cpsnr(gt: &[[f32; 3]], out: &[[f32; 3]], w: u32, h: u32, border: u32) -> f64 { unimplemented!() }
    pub fn false_color(lab: &[[f32; 3]], mask: &[bool]) -> f64 { unimplemented!() }
    pub fn zipper(rgb: &[[f32; 3]], w: u32, h: u32, edge_mask: &[bool]) -> f64 { unimplemented!() }
    /// Năng lượng phổ tại f ∈ {1/6, 1/3} cyc/px chia năng lượng nhiễu nền (vùng phẳng 256²).
    pub fn maze_ratio(g_channel: &[f32], w: u32, h: u32) -> f64 { unimplemented!() }
}
