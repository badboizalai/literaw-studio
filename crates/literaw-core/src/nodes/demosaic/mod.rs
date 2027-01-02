//! SPEC-P03 T-P03-01 — kiểu hợp đồng N04 demosaic: `DemosaicAlgo`, `resolve_algo`, `key_ext`,
//! và layout uniform `DemosaicParams`/`AlgoParams` khớp `literaw-gpu/shaders/demosaic/common.wgsl`.
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use crate::geom::VignetteParamsGpu;
use crate::graph::cache::{CacheEntry, CachePayload};
use crate::graph::exec_cpu::{ExecError, NodeExec, NodeInput};
use crate::graph::registry::NodeId;
use crate::nodes::highlight::HighlightRecon;
use crate::nodes::lens_vignette::vignette_gain;
use crate::optics::VignetteModel;
use crate::params::{DemosaicMethod, DevelopParams, HlReconstruct};
use bytemuck::{Pod, Zeroable};
use literaw_gpu::develop::{DemosaicKernel, DevelopError, DevelopGpu};
use rayon::prelude::*;
use tracing::{debug_span, field};

use halfsize::halfsize_cpu;
use hq::{HALO_HQ, hq_cpu};
use markesteijn::{
    HALO_M1, HALO_M3, halfsize_phase, markesteijn1_cpu, markesteijn3_cpu, xtrans_tables,
};
use normalize::{NormMosaic, RawMosaic, normalize_cpu, normalize_tile_cpu};
use pad::{Cfa, reflect_cfa};
use rcd::{HALO_RCD, rcd_cpu};
use tile::{Roi, TilePlan};

pub mod falsecolor;
pub mod halfsize;
pub mod hq;
pub mod markesteijn;
pub mod normalize;
pub mod pad;
pub mod rcd;
pub mod tile;

/// shortcut: bản tạm của `literaw_core::graph::Quality` (SPEC-P02 graph_types.rs chưa có trong repo);
/// thay bằng type đó khi graph module được merge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quality {
    Interactive,
    Settled,
    Export,
}

/// Thuật toán sau khi giải quyết `auto` (REQ-P03-08). Giá trị u8 ổn định — nằm trong cache key ext.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum DemosaicAlgo {
    HalfSize = 1,
    Rcd = 2,
    Hq = 3,
    Markesteijn1 = 4,
    Markesteijn3 = 5,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CfaKind {
    Bayer,
    XTrans,
}

/// REQ-P03-08/09. `first_frame` = render đầu tiên sau khi mở ảnh.
/// Trả về (algo, warn_mismatch).
#[must_use]
pub fn resolve_algo(
    method: DemosaicMethod,
    cfa: CfaKind,
    q: Quality,
    level: u8,
    first_frame: bool,
) -> (DemosaicAlgo, bool) {
    let bayer = cfa == CfaKind::Bayer;
    let (algo, warn) = match method {
        DemosaicMethod::Auto => {
            let fast = q == Quality::Interactive || (q == Quality::Settled && level >= 1);
            let algo = match (fast, bayer) {
                (true, true) => DemosaicAlgo::Rcd,
                (true, false) => DemosaicAlgo::Markesteijn1,
                (false, true) => DemosaicAlgo::Hq,
                (false, false) => DemosaicAlgo::Markesteijn3,
            };
            (algo, false)
        }
        DemosaicMethod::Rcd if bayer => (DemosaicAlgo::Rcd, false),
        DemosaicMethod::Rcd => (DemosaicAlgo::Markesteijn1, true),
        DemosaicMethod::Hq if bayer => (DemosaicAlgo::Hq, false),
        DemosaicMethod::Hq => (DemosaicAlgo::Markesteijn3, true),
        DemosaicMethod::Markesteijn1 if bayer => (DemosaicAlgo::Rcd, true),
        DemosaicMethod::Markesteijn1 => (DemosaicAlgo::Markesteijn1, false),
        DemosaicMethod::Markesteijn3 if bayer => (DemosaicAlgo::Hq, true),
        DemosaicMethod::Markesteijn3 => (DemosaicAlgo::Markesteijn3, false),
    };
    if first_frame {
        (DemosaicAlgo::HalfSize, warn)
    } else {
        (algo, warn)
    }
}

/// Key ext (plan §6) — nối vào cache_key của P02. `hl_impl_version` bị ép 0 khi `hl == Off` (REQ-P02-35).
#[must_use]
pub fn key_ext(
    algo: DemosaicAlgo,
    tile: u32,
    halo: u32,
    hl: HlReconstruct,
    hl_impl_version: u32,
) -> [u8; 12] {
    let t = u16::try_from(tile).unwrap_or(u16::MAX).to_le_bytes();
    let ver = if hl == HlReconstruct::Off {
        0
    } else {
        hl_impl_version
    };
    let v = ver.to_le_bytes();
    [
        algo as u8,
        t[0],
        t[1],
        u8::try_from(halo).unwrap_or(u8::MAX),
        hl as u8,
        v[0],
        v[1],
        v[2],
        v[3],
        0,
        0,
        0,
    ]
}

/// Giai đoạn H (highlight reconstruction, DEC-036) cuối N04: sau demosaic, trước finalize.
/// `DemosaicNode` mặc định dùng [`HighlightRecon`] (SPEC-P05).
pub trait HighlightStage: Send + Sync {
    /// Đi vào key ext khi `hl_reconstruct ≠ off`.
    fn impl_version(&self) -> u32;
    /// Halo cộng thêm (≤ 8 px).
    fn halo(&self, mode: HlReconstruct) -> u32;
    /// Có cần dựng trường trên toàn ảnh trước khi cắt ROI?
    fn needs_full_frame(&self, _: HlReconstruct) -> bool {
        false
    }
    /// Sửa tại chỗ `rgb` (cùng cỡ `mosaic`, miền `×wb_ref`).
    /// Đầu vào là tile gồm halo, hoặc toàn ảnh nếu `needs_full_frame`.
    fn apply(&self, mode: HlReconstruct, mosaic: &NormMosaic<'_>, rgb: &mut [[f32; 3]]);
}

/// Giai đoạn H rỗng.
pub struct NoHighlight;

impl HighlightStage for NoHighlight {
    fn impl_version(&self) -> u32 {
        0
    }
    fn halo(&self, _: HlReconstruct) -> u32 {
        0
    }
    fn apply(&self, _: HlReconstruct, _: &NormMosaic<'_>, _: &mut [[f32; 3]]) {}
}

/// Ngưỡng clip theo `wb_ref` (REQ-P03-02) — khớp `AlgoParams::clip_frac`.
pub const CLIP_FRAC: f32 = 0.995;

/// Bitmask kênh (R=1, G=2, B=4) có mẫu clip trong khối `side × side` gốc `(x0, y0)`.
pub(crate) fn clip_bits(m: &NormMosaic<'_>, x0: i32, y0: i32, side: i32) -> u8 {
    let mut bits = 0u8;
    for y in y0..y0 + side {
        for x in x0..x0 + side {
            let c = m.cfa.color_at_signed(y, x);
            if m.sample(x, y) >= CLIP_FRAC * m.wb_ref[usize::from(c)] {
                bits |= 1 << c;
            }
        }
    }
    bits
}

/// Finalize một pixel (plan §3.7): `rgb / wb_ref`, A = bitmask kênh có mẫu clip trong khối
/// `side × side` gốc `(x0, y0)` của mosaic N01. Không kẹp trên.
#[must_use]
pub fn finalize_px(rgb: [f32; 3], m: &NormMosaic<'_>, x0: i32, y0: i32, side: i32) -> [f32; 4] {
    let wb = m.wb_ref;
    let bits = clip_bits(m, x0, y0, side);
    [
        rgb[0] / wb[0],
        rgb[1] / wb[1],
        rgb[2] / wb[2],
        f32::from(bits),
    ]
}

/// Dữ liệu RAW mà N04 đọc.
/// N04 reads this source through N01 and, when a profile is resolved, N02.
#[derive(Debug, Clone)]
pub struct DemosaicSource {
    pub mosaic: Arc<[u16]>,
    pub width: u32,
    pub height: u32,
    pub cfa: Cfa,
    /// len = period².
    pub black_per_cfa: Vec<f32>,
    pub white: f32,
    /// WB as-shot `[R, G, B]`, G = 1.
    pub wb_ref: [f32; 3],
    pub partial: bool,
}

impl DemosaicSource {
    /// Raw samples and normalization data shared by full and half-size demosaic.
    #[must_use]
    pub fn raw_mosaic(&self) -> RawMosaic<'_> {
        RawMosaic {
            mosaic: &self.mosaic,
            width: self.width,
            height: self.height,
            cfa: &self.cfa,
            black_per_cfa: &self.black_per_cfa,
            white: self.white,
            wb_ref: self.wb_ref,
        }
    }
}

/// Side and origin `(y, x)` of the blocks one half-size pixel averages.
pub(crate) fn superpixel(cfa: &Cfa) -> Option<(u8, (u8, u8))> {
    match cfa {
        Cfa::Bayer(_) => Some((2, (0, 0))),
        Cfa::XTrans(pattern) => Some((3, halfsize_phase(pattern)?)),
        Cfa::None => None,
    }
}

/// Cách một lần chạy N04 được giải quyết.
struct Plan {
    /// Theo `resolve_algo` (REQ-P03-08).
    algo: DemosaicAlgo,
    tile: u32,
    /// Halo thuật toán + halo giai đoạn H.
    halo: u32,
}

/// N04 — demosaic + giai đoạn H + finalize. Đầu ra CPU: RGBA f32 `roi.w × roi.h` (half-size:
/// `⌊w/2⌋×⌊h/2⌋` Bayer, khối 3×3 X-Trans), camera-native linear, A = clip bitmask.
pub struct DemosaicNode {
    source: Arc<DemosaicSource>,
    highlight: Arc<dyn HighlightStage>,
    vignette: Option<VignetteParamsGpu>,
    first_frame: AtomicBool,
    warned: AtomicBool,
}

/// Tile origin, padded width, normalized mosaic and demosaiced RGB.
type TileRgb = ([i32; 2], u32, Vec<f32>, Vec<[f32; 3]>);

impl DemosaicNode {
    /// Lần chạy thành công đầu tiên sau khi tạo (mở ảnh) dùng half-size.
    #[must_use]
    pub fn new(source: Arc<DemosaicSource>) -> Self {
        Self {
            source,
            highlight: Arc::new(HighlightRecon),
            vignette: None,
            first_frame: AtomicBool::new(true),
            warned: AtomicBool::new(false),
        }
    }

    /// For an image whose opening frame is already shown, or an export: never half-size.
    #[must_use]
    pub fn after_open(source: Arc<DemosaicSource>) -> Self {
        Self {
            first_frame: AtomicBool::new(false),
            ..Self::new(source)
        }
    }

    pub(crate) fn source(&self) -> &DemosaicSource {
        &self.source
    }

    pub(crate) fn vignette(&self) -> Option<&VignetteParamsGpu> {
        self.vignette.as_ref()
    }

    #[must_use]
    pub fn with_highlight(mut self, stage: Arc<dyn HighlightStage>) -> Self {
        self.highlight = stage;
        self
    }

    /// Applies the resolved N02 correction in source coordinates before demosaic.
    #[must_use]
    pub fn with_vignette(mut self, vignette: VignetteParamsGpu) -> Self {
        self.set_vignette(vignette);
        self
    }

    /// See [`Self::with_vignette`].
    pub fn set_vignette(&mut self, vignette: VignetteParamsGpu) {
        self.vignette = (vignette.enabled != 0 && vignette.v != 0.0).then_some(vignette);
    }

    fn plan(&self, p: &DevelopParams, quality: Quality, level: u8) -> Plan {
        let kind = match self.source.cfa {
            Cfa::XTrans(_) => CfaKind::XTrans,
            Cfa::Bayer(_) | Cfa::None => CfaKind::Bayer,
        };
        let first = self.first_frame.load(Ordering::Relaxed);
        let (algo, mismatch) = resolve_algo(p.demosaic.method, kind, quality, level, first);
        // Here and not per run: the key may find the equivalent method's result in a cache.
        if mismatch && !self.warned.swap(true, Ordering::Relaxed) {
            tracing::warn!(?algo, "demosaic.method không hợp CFA");
        }
        let (tile, halo) = match algo {
            DemosaicAlgo::HalfSize => (0, 0),
            DemosaicAlgo::Rcd => (1024, HALO_RCD),
            DemosaicAlgo::Hq => (1024, HALO_HQ),
            DemosaicAlgo::Markesteijn1 => (512, HALO_M1),
            DemosaicAlgo::Markesteijn3 => (512, HALO_M3),
        };
        let hl = p.exposure.hl_reconstruct;
        let extra = if hl == HlReconstruct::Off || algo == DemosaicAlgo::HalfSize {
            0
        } else {
            self.highlight.halo(hl)
        };
        Plan {
            algo,
            tile,
            halo: halo + extra,
        }
    }

    /// Key ext của lần `run_cpu` kế tiếp với cùng tham số (plan §6).
    #[must_use]
    pub fn key_ext(&self, p: &DevelopParams, quality: Quality, level: u8) -> [u8; 12] {
        let plan = self.plan(p, quality, level);
        key_ext(
            plan.algo,
            plan.tile,
            plan.halo,
            p.exposure.hl_reconstruct,
            self.highlight.impl_version(),
        )
    }

    fn check_source(&self) -> Result<(), ExecError> {
        let s = &*self.source;
        let cfa_ok = match &s.cfa {
            Cfa::Bayer(m) => m.as_flattened().iter().all(|&c| c <= 2),
            Cfa::XTrans(m) => m.as_flattened().iter().all(|&c| c <= 2),
            Cfa::None => false,
        };
        if !cfa_ok || s.width == 0 || s.height == 0 || s.mosaic.is_empty() {
            return Err(unsupported_cfa());
        }
        if !s.wb_ref.iter().all(|w| w.is_finite() && *w > 0.0) {
            return Err(ExecError::Other("invalid wb_ref".into()));
        }
        Ok(())
    }

    /// Keep the N01 samples for H and the clip mask. Virtual CFA padding samples the
    /// correction at the reflected source position, just as it samples the RAW value there.
    fn vignette_region(
        &self,
        data: &[f32],
        width: u32,
        origin: [i32; 2],
    ) -> Result<Option<Vec<f32>>, ExecError> {
        let Some(v) = &self.vignette else {
            return Ok(None);
        };
        let source = &self.source;
        let period = source.cfa.period_u32();
        let model = VignetteModel {
            k: [v.k[0], v.k[1], v.k[2]].map(f64::from),
        };
        let [cx, cy] = v.center.map(f64::from);
        let dx: Vec<_> = (0..width)
            .map(|x| {
                let x = reflect_cfa(origin[0] + x.cast_signed(), source.width, period);
                (f64::from(x) - cx).powi(2)
            })
            .collect();
        let mut corrected = alloc(data.len())?;
        for (y, row) in (0u32..).zip(data.chunks_exact(width as usize)) {
            let y = reflect_cfa(origin[1] + y.cast_signed(), source.height, period);
            let dy = (f64::from(y) - cy).powi(2);
            corrected.extend(row.iter().zip(&dx).map(|(&sample, &dx)| {
                let radius = (dx + dy).sqrt() / f64::from(v.r_norm);
                sample * vignette_gain(&model, radius, f64::from(v.v))
            }));
        }
        Ok(Some(corrected))
    }

    /// shortcut: half-size không có mosaic cùng cỡ nên giai đoạn H bị bỏ qua ở khung này;
    /// SPEC-P05 quyết định cách áp nếu cần.
    fn run_halfsize(&self, input: &NodeInput<'_>, roi: Roi) -> Result<Vec<[f32; 4]>, ExecError> {
        let norm = normalize_cpu(&self.source.raw_mosaic(), roi).map_err(other)?;
        check_cancel(input)?;
        let cfa = self.source.cfa.shifted(roi.y, roi.x);
        let m = NormMosaic {
            data: &norm,
            width: roi.w,
            height: roi.h,
            cfa: &cfa,
            wb_ref: self.source.wb_ref,
        };
        let corrected =
            self.vignette_region(&norm, roi.w, [roi.x.cast_signed(), roi.y.cast_signed()])?;
        let half = halfsize_cpu(&NormMosaic {
            data: corrected.as_deref().unwrap_or(&norm),
            ..m
        })
        .map_err(|_| unsupported_cfa())?;
        check_cancel(input)?;
        // Khối của mỗi pixel ra: 2×2 gốc (0,0) (Bayer) / 3×3 gốc theo pha half-size (X-Trans).
        let (side, (py, px)) = superpixel(&cfa).ok_or_else(unsupported_cfa)?;
        let side = i32::from(side);
        let mut out = alloc(half.rgb.len())?;
        for (i, &rgb) in (0u32..).zip(&half.rgb) {
            let x = i32::from(px) + side * (i % half.width).cast_signed();
            let y = i32::from(py) + side * (i / half.width).cast_signed();
            out.push(finalize_px(rgb, &m, x, y, side));
        }
        Ok(out)
    }

    #[allow(clippy::too_many_lines)] // kernel, highlights and commit share one tile layout
    fn run_tiles(
        &self,
        p: &DevelopParams,
        input: &NodeInput<'_>,
        algo: DemosaicAlgo,
        tiles: &TilePlan,
        roi: Roi,
        full_frame: Option<Roi>,
    ) -> Result<Vec<[f32; 4]>, ExecError> {
        let s = &*self.source;
        let hl = p.exposure.hl_reconstruct;
        let len = (roi.w as usize)
            .checked_mul(roi.h as usize)
            .ok_or(ExecError::Oom)?;
        let mut out = alloc(len)?;
        out.resize(len, [0.0; 4]);
        let mut frame = Vec::new();
        if let Some(full) = full_frame {
            let len = (full.w as usize)
                .checked_mul(full.h as usize)
                .ok_or(ExecError::Oom)?;
            frame = alloc(len)?;
            frame.resize(len, [0.0; 3]);
        }
        let period = s.cfa.period_u32().cast_signed();
        let par_tiles = matches!(
            algo,
            DemosaicAlgo::Markesteijn1 | DemosaicAlgo::Markesteijn3
        ) && tiles.tiles.len() > 1;
        let run_one = |tile: &tile::TileRect| -> Result<TileRgb, ExecError> {
            check_cancel(input)?;
            let data = normalize_tile_cpu(&s.raw_mosaic(), tile).map_err(other)?;
            let [tw, th] = tile.padded_extent();
            let [ox, oy] = tile.tile_origin();
            let cfa = s.cfa.shifted(
                oy.rem_euclid(period).cast_unsigned(),
                ox.rem_euclid(period).cast_unsigned(),
            );
            let m = NormMosaic {
                data: &data,
                width: tw,
                height: th,
                cfa: &cfa,
                wb_ref: s.wb_ref,
            };
            check_cancel(input)?;
            let corrected = self.vignette_region(&data, tw, [ox, oy])?;
            let input_mosaic = NormMosaic {
                data: corrected.as_deref().unwrap_or(&data),
                ..m
            };
            let mut rgb = match algo {
                DemosaicAlgo::Rcd => rcd_cpu(&input_mosaic).map_err(|_| unsupported_cfa())?,
                DemosaicAlgo::Hq => hq_cpu(&input_mosaic).map_err(|_| unsupported_cfa())?,
                DemosaicAlgo::Markesteijn1 => {
                    markesteijn1_cpu(&input_mosaic).map_err(|_| unsupported_cfa())?
                }
                DemosaicAlgo::Markesteijn3 => {
                    markesteijn3_cpu(&input_mosaic).map_err(|_| unsupported_cfa())?
                }
                DemosaicAlgo::HalfSize => {
                    return Err(ExecError::Other("no tiled kernel".into()));
                }
            };
            check_cancel(input)?;
            if full_frame.is_none() && hl != HlReconstruct::Off {
                self.highlight.apply(hl, &m, &mut rgb);
                check_cancel(input)?;
            }
            Ok(([ox, oy], tw, data, rgb))
        };
        let mut commit_tile =
            |tile: &tile::TileRect, [ox, oy]: [i32; 2], tw: u32, data: &[f32], rgb: &[[f32; 3]]| {
                let core = tile.core;
                if full_frame.is_some() {
                    // Ghép lõi trước H để các tile dùng chung trường sắc độ và bỏ halo ảo.
                    let src_x = (core.x.cast_signed() - ox).unsigned_abs() as usize;
                    let w = core.w as usize;
                    for y in core.y..core.y + core.h {
                        let src_y = (y.cast_signed() - oy).unsigned_abs() as usize;
                        let src = src_y * tw as usize + src_x;
                        let dst = y as usize * s.width as usize + core.x as usize;
                        frame[dst..dst + w].copy_from_slice(&rgb[src..src + w]);
                    }
                    return;
                }
                let th = tile.padded_extent()[1];
                let cfa = s.cfa.shifted(
                    oy.rem_euclid(period).cast_unsigned(),
                    ox.rem_euclid(period).cast_unsigned(),
                );
                let m = NormMosaic {
                    data,
                    width: tw,
                    height: th,
                    cfa: &cfa,
                    wb_ref: s.wb_ref,
                };
                for y in core.y..core.y + core.h {
                    let ty = y.cast_signed() - oy;
                    let row = (y - roi.y) as usize * roi.w as usize;
                    for x in core.x..core.x + core.w {
                        let tx = x.cast_signed() - ox;
                        let at = (ty.unsigned_abs() * tw + tx.unsigned_abs()) as usize;
                        out[row + (x - roi.x) as usize] =
                            finalize_px(rgb[at], &m, tx - 1, ty - 1, 3);
                    }
                }
            };
        if par_tiles {
            let batch_size = rayon::current_num_threads().max(1);
            for batch in tiles.tiles.chunks(batch_size) {
                let done: Vec<_> = batch
                    .par_iter()
                    .map(|tile| run_one(tile).map(|res| (tile, res)))
                    .collect::<Result<_, _>>()?;
                for (tile, (origin, tw, data, rgb)) in done {
                    commit_tile(tile, origin, tw, &data, &rgb);
                }
            }
        } else {
            for tile in &tiles.tiles {
                let (origin, tw, data, rgb) = run_one(tile)?;
                commit_tile(tile, origin, tw, &data, &rgb);
            }
        }
        if full_frame.is_some() {
            self.finish_full_frame(p, input, roi, &mut frame, &mut out)?;
        }
        Ok(out)
    }

    fn finish_full_frame(
        &self,
        p: &DevelopParams,
        input: &NodeInput<'_>,
        roi: Roi,
        frame: &mut [[f32; 3]],
        out: &mut [[f32; 4]],
    ) -> Result<(), ExecError> {
        let s = &self.source;
        let full = Roi {
            x: 0,
            y: 0,
            w: s.width,
            h: s.height,
        };
        let norm = normalize_cpu(&self.source.raw_mosaic(), full).map_err(other)?;
        let mosaic = NormMosaic {
            data: &norm,
            width: full.w,
            height: full.h,
            cfa: &s.cfa,
            wb_ref: s.wb_ref,
        };
        check_cancel(input)?;
        self.highlight
            .apply(p.exposure.hl_reconstruct, &mosaic, frame);
        check_cancel(input)?;
        let row_w = roi.w as usize;
        let stride = s.width as usize;
        out.par_chunks_mut(row_w.max(1))
            .enumerate()
            .for_each(|(dy, dst_row)| {
                let y = roi.y + u32::try_from(dy).unwrap_or(0);
                let src_row = &frame[y as usize * stride + roi.x as usize..][..row_w];
                for (dx, (dst, &px)) in dst_row.iter_mut().zip(src_row).enumerate() {
                    let x = roi.x + u32::try_from(dx).unwrap_or(0);
                    *dst = finalize_px(px, &mosaic, x.cast_signed() - 1, y.cast_signed() - 1, 3);
                }
            });
        Ok(())
    }

    #[allow(clippy::too_many_lines)]
    pub(crate) fn render_l0_gpu(
        &self,
        p: &DevelopParams,
        input: &NodeInput<'_>,
        gpu: &DevelopGpu,
    ) -> Result<Option<Vec<[f32; 4]>>, ExecError> {
        check_cancel(input)?;
        self.check_source()?;
        // GPU N01 does not apply the source-space correction used by CPU N02.
        if self.vignette.is_some() {
            return Ok(None);
        }
        let plan = self.plan(p, input.quality, input.level);
        let s = &self.source;
        let tables = match (&s.cfa, plan.algo) {
            (Cfa::XTrans(cfa), DemosaicAlgo::Markesteijn1) => {
                Some(xtrans_tables(cfa, 1).map_err(other)?)
            }
            (Cfa::XTrans(cfa), DemosaicAlgo::Markesteijn3) => {
                Some(xtrans_tables(cfa, 3).map_err(other)?)
            }
            _ => None,
        };
        let kernel = match (plan.algo, tables.as_ref()) {
            (DemosaicAlgo::Rcd, _) => DemosaicKernel::Rcd,
            (DemosaicAlgo::Hq, _) => DemosaicKernel::Hq,
            (_, Some(t)) => DemosaicKernel::XTrans {
                header: [
                    t.n_dirs,
                    t.halfsize_phase.0.into(),
                    t.halfsize_phase.1.into(),
                    0,
                ],
                taps: &t.taps,
            },
            _ => return Ok(None),
        };

        let span = debug_span!("node", id = "N04.gpu", algo = ?plan.algo);
        let _entered = span.enter();
        let algo = AlgoParams {
            eps: 1e-5,
            clip_frac: CLIP_FRAC,
            green_clamp: 0.25,
            decide_tau: 0.1,
            homog_k: 8.0,
            select_frac: 0.875,
            n_dirs: tables.as_ref().map_or(0, |t| t.n_dirs),
            pass_index: 0,
        };
        let period = s.cfa.period_u32();
        let mut params = DemosaicParams::zeroed();
        params.image_size = [s.width, s.height];
        params.cfa_period = period;
        params.algo = plan.algo as u32;
        params.wb_ref[..3].copy_from_slice(&s.wb_ref);
        for (i, &black) in s
            .black_per_cfa
            .iter()
            .enumerate()
            .take(s.cfa.period().pow(2))
        {
            let range = s.white - black;
            params.black[i / 4][i % 4] = black;
            params.inv_range[i / 4][i % 4] = if range > 0.0 && range.is_finite() {
                range.recip()
            } else {
                0.0
            };
        }
        for (i, c) in
            (0..period * period).map(|i| (i as usize, s.cfa.color_at(i / period, i % period)))
        {
            params.cfa[i / 4][i % 4] = c.into();
        }

        let roi = Roi {
            x: 0,
            y: 0,
            w: s.width,
            h: s.height,
        };
        let halo = plan.halo + u32::from(plan.algo == DemosaicAlgo::Markesteijn1);
        let tile_sizes: &[u32] = if plan.tile > 512 {
            &[plan.tile, 512]
        } else {
            &[plan.tile.max(512)]
        };
        let mut rgb = None;
        for &tile_size in tile_sizes {
            let tiles = TilePlan::new(s.width, s.height, roi, tile_size, halo, &s.cfa);
            let uniforms = tiles
                .tiles
                .iter()
                .take_while(|_| !input.cancel.is_cancelled())
                .map(|t| {
                    let Roi { x, y, w, h } = t.core;
                    let params = DemosaicParams {
                        tile_origin: t.tile_origin(),
                        tile_size: t.padded_extent(),
                        core_origin: [halo; 2],
                        core_size: [w, h],
                        ..params
                    };
                    (params, [x, y, w, h], halo)
                });
            match gpu.demosaic(&s.mosaic, (s.width, s.height), kernel, &algo, uniforms) {
                Ok(frame) => {
                    rgb = Some(frame);
                    break;
                }
                Err(error) => {
                    check_cancel(input)?;
                    tracing::warn!(%error, tile_size, "N04 GPU demosaic failed");
                    if matches!(error, DevelopError::Lost) {
                        break;
                    }
                }
            }
        }
        check_cancel(input)?;
        let Some(mut rgb) = rgb else {
            return Ok(None);
        };
        if !rgb.par_iter().flatten().all(|v| v.is_finite()) {
            tracing::warn!("N04 GPU demosaic returned non-finite pixels, falling back to CPU");
            return Ok(None);
        }
        let mut out = alloc(rgb.len())?;
        out.resize(rgb.len(), [0.0; 4]);
        self.finish_full_frame(p, input, roi, &mut rgb, &mut out)?;
        Ok(Some(out))
    }
}

fn unsupported_cfa() -> ExecError {
    ExecError::Other("unsupported_cfa".into())
}

fn other(e: impl std::fmt::Display) -> ExecError {
    ExecError::Other(e.to_string())
}

fn check_cancel(input: &NodeInput<'_>) -> Result<(), ExecError> {
    if input.cancel.is_cancelled() {
        return Err(ExecError::Cancelled);
    }
    Ok(())
}

/// Vec đã giữ chỗ; hết bộ nhớ trả `Oom` thay vì abort.
fn alloc<T>(len: usize) -> Result<Vec<T>, ExecError> {
    let mut v = Vec::new();
    v.try_reserve_exact(len).map_err(|_| ExecError::Oom)?;
    Ok(v)
}

impl DemosaicNode {
    /// The pixels and the level of one run.
    pub(crate) fn render_rgba(
        &self,
        p: &DevelopParams,
        input: &NodeInput<'_>,
    ) -> Result<(Vec<[f32; 4]>, u8), ExecError> {
        check_cancel(input)?;
        self.check_source()?;
        let s = &*self.source;
        let r = input.roi;
        let inside =
            |at: u32, len: u32, max: u32| at.checked_add(len).is_some_and(|end| end <= max);
        if r.w == 0 || r.h == 0 || !inside(r.x, r.w, s.width) || !inside(r.y, r.h, s.height) {
            return Err(ExecError::Other("roi out of image bounds".into()));
        }
        let roi = Roi {
            x: r.x,
            y: r.y,
            w: r.w,
            h: r.h,
        };
        let plan = self.plan(p, input.quality, input.level);
        // M1 phụ thuộc 13 px, hơn halo hợp đồng 1 px (verification.md, chờ CHG).
        let halo = plan.halo + u32::from(plan.algo == DemosaicAlgo::Markesteijn1);
        let full_frame = (plan.algo != DemosaicAlgo::HalfSize
            && self.highlight.needs_full_frame(p.exposure.hl_reconstruct))
        .then_some(Roi {
            x: 0,
            y: 0,
            w: s.width,
            h: s.height,
        });
        let tiles = TilePlan::new(
            s.width,
            s.height,
            full_frame.unwrap_or(roi),
            plan.tile,
            halo,
            &s.cfa,
        );
        #[cfg(test)]
        tests::init_span_recorder();
        let span = debug_span!(
            "node",
            id = "N04",
            algo = ?plan.algo,
            level = input.level,
            tiles = tiles.tiles.len(),
            partial = s.partial,
            ms = field::Empty
        );
        let _entered = span.enter();
        let start = Instant::now();
        let (out, level) = if plan.algo == DemosaicAlgo::HalfSize {
            (self.run_halfsize(input, roi)?, input.level.max(1))
        } else {
            let out = self.run_tiles(p, input, plan.algo, &tiles, roi, full_frame)?;
            (out, input.level)
        };
        span.record("ms", start.elapsed().as_secs_f64() * 1e3);
        self.first_frame.store(false, Ordering::Relaxed);
        Ok((out, level))
    }
}

impl NodeExec for DemosaicNode {
    fn id(&self) -> NodeId {
        NodeId("N04")
    }

    fn run_cpu(&self, p: &DevelopParams, input: NodeInput<'_>) -> Result<CacheEntry, ExecError> {
        let (out, level) = self.render_rgba(p, &input)?;
        let bytes = size_of_val(out.as_slice()) as u64;
        Ok(CacheEntry::new(
            CachePayload::Cpu(Arc::from(out.as_flattened())),
            bytes,
            self.id(),
            level,
            String::new(),
        ))
    }
}

/// Uniform N04/N01 — `#[repr(C)]`, 496 byte (xem common.wgsl).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct DemosaicParams {
    pub tile_origin: [i32; 2],
    pub tile_size: [u32; 2],
    pub image_size: [u32; 2],
    pub core_origin: [u32; 2],
    pub core_size: [u32; 2],
    pub cfa_period: u32,
    pub algo: u32,
    pub black: [[f32; 4]; 9],
    pub inv_range: [[f32; 4]; 9],
    pub cfa: [[u32; 4]; 9],
    pub wb_ref: [f32; 4],
}

/// Hằng số thuật toán — 32 byte (xem common.wgsl).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct AlgoParams {
    pub eps: f32,
    pub clip_frac: f32,
    pub green_clamp: f32,
    pub decide_tau: f32,
    pub homog_k: f32,
    pub select_frac: f32,
    pub n_dirs: u32,
    pub pass_index: u32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::DemosaicMethod as M;
    use std::cell::RefCell;
    use std::mem::{offset_of, size_of};
    use std::sync::Once;
    use tokio_util::sync::CancellationToken;

    // TC-UNIT-DEMOS-004: bảng resolve_algo (REQ-P03-08/09)
    #[test]
    fn resolve_table() {
        use CfaKind::{Bayer as B, XTrans as X};
        use DemosaicAlgo as A;
        use Quality::{Export, Interactive, Settled};
        type Case = (M, CfaKind, Quality, u8, bool, (A, bool));
        let cases: &[Case] = &[
            (M::Auto, B, Interactive, 0, true, (A::HalfSize, false)),
            (M::Auto, X, Export, 0, true, (A::HalfSize, false)),
            (M::Auto, B, Interactive, 0, false, (A::Rcd, false)),
            (M::Auto, X, Interactive, 0, false, (A::Markesteijn1, false)),
            (M::Auto, B, Settled, 1, false, (A::Rcd, false)),
            (M::Auto, X, Settled, 2, false, (A::Markesteijn1, false)),
            (M::Auto, B, Settled, 0, false, (A::Hq, false)),
            (M::Auto, X, Settled, 0, false, (A::Markesteijn3, false)),
            (M::Auto, B, Export, 3, false, (A::Hq, false)),
            (M::Auto, X, Export, 0, false, (A::Markesteijn3, false)),
            (M::Rcd, B, Settled, 0, false, (A::Rcd, false)),
            (M::Hq, B, Export, 0, false, (A::Hq, false)),
            (
                M::Markesteijn1,
                X,
                Settled,
                0,
                false,
                (A::Markesteijn1, false),
            ),
            (
                M::Markesteijn3,
                X,
                Export,
                0,
                false,
                (A::Markesteijn3, false),
            ),
            (M::Rcd, X, Settled, 0, false, (A::Markesteijn1, true)),
            (M::Hq, X, Export, 0, false, (A::Markesteijn3, true)),
            (M::Markesteijn1, B, Settled, 0, false, (A::Rcd, true)),
            (M::Markesteijn3, B, Export, 0, false, (A::Hq, true)),
        ];
        for &(m, cfa, q, lvl, ff, want) in cases {
            assert_eq!(
                resolve_algo(m, cfa, q, lvl, ff),
                want,
                "{m:?} {cfa:?} {q:?} L{lvl} ff={ff}"
            );
        }
    }

    // TC-UNIT-DEMOS-004: key_ext (cache key, REQ-P02-35)
    #[test]
    fn key_ext_layout() {
        assert_eq!(
            key_ext(DemosaicAlgo::Hq, 1024, 16, HlReconstruct::Clip, 7),
            [3, 0x00, 0x04, 16, 1, 7, 0, 0, 0, 0, 0, 0]
        );
        assert_eq!(
            key_ext(DemosaicAlgo::Rcd, 512, 8, HlReconstruct::Off, 9)[5..9],
            [0, 0, 0, 0]
        );
    }

    // TC-UNIT-DEMOS-007: size_of khớp 496 / 32 + Pod/Zeroable
    #[test]
    fn uniform_sizes() {
        assert_eq!(size_of::<DemosaicParams>(), 496);
        assert_eq!(size_of::<AlgoParams>(), 32);
        assert_eq!(bytemuck::bytes_of(&DemosaicParams::zeroed()).len(), 496);
        assert_eq!(bytemuck::bytes_of(&AlgoParams::zeroed()).len(), 32);
    }

    // TC-UNIT-DEMOS-007: offset Rust khớp offset naga reflect từ common.wgsl
    #[test]
    fn uniform_offsets_match_naga() {
        let src = format!(
            "{}\n@group(0) @binding(0) var<uniform> U : DemosaicParams;\n@group(0) @binding(1) var<uniform> A : AlgoParams;\n",
            include_str!("../../../../literaw-gpu/shaders/demosaic/common.wgsl")
        );
        let Ok(module) = naga::front::wgsl::parse_str(&src) else {
            panic!("common.wgsl không parse được");
        };
        let flags = naga::valid::ValidationFlags::all();
        if naga::valid::Validator::new(flags, naga::valid::Capabilities::empty())
            .validate(&module)
            .is_err()
        {
            panic!("common.wgsl không validate");
        }
        let p = [
            ("tile_origin", offset_of!(DemosaicParams, tile_origin)),
            ("tile_size", offset_of!(DemosaicParams, tile_size)),
            ("image_size", offset_of!(DemosaicParams, image_size)),
            ("core_origin", offset_of!(DemosaicParams, core_origin)),
            ("core_size", offset_of!(DemosaicParams, core_size)),
            ("cfa_period", offset_of!(DemosaicParams, cfa_period)),
            ("algo", offset_of!(DemosaicParams, algo)),
            ("black", offset_of!(DemosaicParams, black)),
            ("inv_range", offset_of!(DemosaicParams, inv_range)),
            ("cfa", offset_of!(DemosaicParams, cfa)),
            ("wb_ref", offset_of!(DemosaicParams, wb_ref)),
        ];
        check_struct(&module, "DemosaicParams", size_of::<DemosaicParams>(), &p);
        let a = [
            ("eps", offset_of!(AlgoParams, eps)),
            ("clip_frac", offset_of!(AlgoParams, clip_frac)),
            ("green_clamp", offset_of!(AlgoParams, green_clamp)),
            ("decide_tau", offset_of!(AlgoParams, decide_tau)),
            ("homog_k", offset_of!(AlgoParams, homog_k)),
            ("select_frac", offset_of!(AlgoParams, select_frac)),
            ("n_dirs", offset_of!(AlgoParams, n_dirs)),
            ("pass_index", offset_of!(AlgoParams, pass_index)),
        ];
        check_struct(&module, "AlgoParams", size_of::<AlgoParams>(), &a);
    }

    const RGGB: Cfa = Cfa::Bayer([[0, 1], [1, 2]]);
    const XTRANS: Cfa = Cfa::XTrans([
        [1, 2, 1, 1, 0, 1],
        [0, 1, 0, 2, 1, 2],
        [1, 2, 1, 1, 0, 1],
        [1, 0, 1, 1, 2, 1],
        [2, 1, 2, 0, 1, 0],
        [1, 0, 1, 1, 2, 1],
    ]);
    const WB: [f32; 3] = [2.0, 1.0, 1.5];

    /// Xám trung tính sau WB (0,25 ở mọi kênh); `hot` = toạ độ x từ đó kênh R bão hoà.
    fn source(cfa: Cfa, n: u32, hot: u32) -> Arc<DemosaicSource> {
        let mosaic: Vec<u16> = (0..n * n)
            .map(|i| {
                let (y, x) = (i / n, i % n);
                let c = usize::from(cfa.color_at(y, x));
                if c == 0 && x >= hot {
                    11_000
                } else {
                    [2250, 3500, 2667][c]
                }
            })
            .collect();
        let p = cfa.period();
        Arc::new(DemosaicSource {
            mosaic: mosaic.into(),
            width: n,
            height: n,
            cfa,
            black_per_cfa: vec![1000.0; p * p],
            white: 11_000.0,
            wb_ref: WB,
            partial: false,
        })
    }

    fn run(
        node: &DemosaicNode,
        p: &DevelopParams,
        n: u32,
        q: Quality,
        level: u8,
        cancel: &CancellationToken,
    ) -> Result<Vec<f32>, ExecError> {
        let entry = node.run_cpu(
            p,
            NodeInput {
                inputs: &[],
                roi: crate::graph::cache::Roi {
                    x: 0,
                    y: 0,
                    w: n,
                    h: n,
                },
                level,
                quality: q,
                cancel,
            },
        )?;
        match &entry.payload {
            CachePayload::Cpu(d) => Ok(d.to_vec()),
            _ => unreachable!("N04 trả f32"),
        }
    }

    // TC-UNIT-DEMOS-002: xám phẳng ⇒ hằng theo kênh, A = 0; R clip ⇒ bit R, không kẹp ở 1.0.
    #[test]
    fn finalize_removes_wb_and_marks_clip() {
        use DemosaicMethod as Me;
        let t = CancellationToken::new();
        let n = 96u32;
        let cases = [
            (RGGB, Me::Auto, true),
            (RGGB, Me::Rcd, false),
            (RGGB, Me::Hq, false),
            (XTRANS, Me::Auto, true),
            (XTRANS, Me::Markesteijn1, false),
            (XTRANS, Me::Markesteijn3, false),
        ];
        for (cfa, method, first) in cases {
            let mut p = DevelopParams::default();
            p.demosaic.method = method;
            let node = DemosaicNode::new(source(cfa.clone(), n, n / 2));
            node.first_frame.store(first, Ordering::Relaxed);
            let out = run(&node, &p, n, Quality::Settled, 0, &t).unwrap();
            let w = (out.len() / 4).isqrt();
            let (flat, hot) = (w / 4, 3 * w / 4);
            let px = |x: usize, y: usize| &out[(y * w + x) * 4..(y * w + x) * 4 + 4];
            for y in w / 4..w / 2 {
                for (got, want) in px(flat, y).iter().zip([0.125, 0.25, 0.25 / 1.5, 0.0]) {
                    assert!(
                        (got - want).abs() < 1e-3,
                        "{cfa:?} {method:?}: {got} {want}"
                    );
                }
                let clip = px(hot, y);
                assert_eq!(clip[3].to_bits(), 1.0f32.to_bits(), "{cfa:?} {method:?}");
                assert!(clip[0] > 0.99, "{cfa:?} {method:?}: {}", clip[0]);
            }
        }
        // Mẫu trên white ⇒ giá trị > 1.0 được giữ nguyên.
        let mut s = (*source(RGGB, 32, 0)).clone();
        s.white = 9000.0;
        let out = run(
            &DemosaicNode::new(Arc::new(s)),
            &DevelopParams::default(),
            32,
            Quality::Export,
            0,
            &t,
        )
        .unwrap();
        assert!(out[0] > 1.2, "{}", out[0]);
    }

    thread_local! {
        static CAPTURED_SPANS: RefCell<Option<Vec<String>>> = const { RefCell::new(None) };
    }

    /// Thu `algo`/`partial` của span `node` trên luồng đang capture.
    struct Spans;

    impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for Spans {
        fn on_new_span(
            &self,
            attrs: &tracing::span::Attributes<'_>,
            _: &tracing::span::Id,
            _: tracing_subscriber::layer::Context<'_, S>,
        ) {
            struct V(String);
            impl tracing::field::Visit for V {
                fn record_debug(&mut self, f: &tracing::field::Field, v: &dyn std::fmt::Debug) {
                    if ["algo", "partial"].contains(&f.name()) {
                        let _ = std::fmt::Write::write_fmt(
                            &mut self.0,
                            format_args!("{}={v:?} ", f.name()),
                        );
                    }
                }
            }
            CAPTURED_SPANS.with_borrow_mut(|capture| {
                if let Some(seen) = capture {
                    let mut v = V(String::new());
                    attrs.record(&mut v);
                    seen.push(v.0.trim_end().to_owned());
                }
            });
        }
    }

    pub(super) fn init_span_recorder() {
        use tracing_subscriber::{Layer, filter::filter_fn, layer::SubscriberExt};

        // Every N04 caller must see this subscriber before tracing caches the callsite interest.
        static INIT: Once = Once::new();
        INIT.call_once(|| {
            let layer = Spans.with_filter(filter_fn(|meta| {
                meta.is_span()
                    && meta.name() == "node"
                    && meta.target() == "literaw_core::nodes::demosaic"
            }));
            tracing::subscriber::set_global_default(tracing_subscriber::registry().with(layer))
                .expect("install N04 test span recorder");
        });
    }

    fn spans(f: impl FnOnce()) -> Vec<String> {
        CAPTURED_SPANS.set(Some(Vec::new()));
        f();
        CAPTURED_SPANS.take().unwrap()
    }

    // TC-UNIT-DEMOS-004: chuỗi mở → kéo → thả → zoom 100% → export quan sát qua span.
    #[test]
    fn auto_chain_over_spans() {
        let t = CancellationToken::new();
        let p = DevelopParams::default();
        let steps = [
            (Quality::Settled, 1),
            (Quality::Interactive, 1),
            (Quality::Settled, 1),
            (Quality::Settled, 0),
            (Quality::Export, 0),
        ];
        for (cfa, want) in [
            (RGGB, ["HalfSize", "Rcd", "Rcd", "Hq", "Hq"]),
            (
                XTRANS,
                [
                    "HalfSize",
                    "Markesteijn1",
                    "Markesteijn1",
                    "Markesteijn3",
                    "Markesteijn3",
                ],
            ),
        ] {
            let node = DemosaicNode::new(source(cfa, 48, 48));
            let mut keys = Vec::new();
            let got = spans(|| {
                // Another test thread can reach the N04 callsite before this render.
                std::thread::scope(|scope| {
                    scope.spawn(|| {
                        let sibling = DemosaicNode::new(source(RGGB, 48, 0));
                        run(&sibling, &p, 48, Quality::Settled, 1, &t).unwrap();
                    });
                });
                for (q, level) in steps {
                    keys.push(node.key_ext(&p, q, level));
                    run(&node, &p, 48, q, level, &t).unwrap();
                }
            });
            let want = want.map(|a| format!("algo={a} partial=false"));
            assert_eq!(got, want);
            assert_ne!(keys[0], keys[1]);
            assert_eq!(keys[1], keys[2]);
            assert_ne!(keys[2], keys[3]);
        }
    }

    /// Giai đoạn H giả: cộng 1 vào G.
    struct AddGreen;
    impl HighlightStage for AddGreen {
        fn impl_version(&self) -> u32 {
            7
        }
        fn halo(&self, _: HlReconstruct) -> u32 {
            8
        }
        fn apply(&self, _: HlReconstruct, _: &NormMosaic<'_>, rgb: &mut [[f32; 3]]) {
            for p in rgb {
                p[1] += 1.0;
            }
        }
    }

    // TC-UNIT-DEMOS-004: hook H chạy trước finalize khi ≠ off; key ext mang hl_mode/version/halo.
    #[test]
    fn highlight_hook_and_key() {
        let t = CancellationToken::new();
        let node = DemosaicNode::new(source(RGGB, 32, 32)).with_highlight(Arc::new(AddGreen));
        node.first_frame.store(false, Ordering::Relaxed);
        let mut p = DevelopParams::default();
        p.exposure.hl_reconstruct = HlReconstruct::Opposed;
        let on = run(&node, &p, 32, Quality::Interactive, 0, &t).unwrap();
        assert!((on[1] - 1.25).abs() < 1e-3);
        assert_eq!(
            node.key_ext(&p, Quality::Interactive, 0)[3..9],
            [16, 2, 7, 0, 0, 0]
        );
        p.exposure.hl_reconstruct = HlReconstruct::Off;
        let off = run(&node, &p, 32, Quality::Interactive, 0, &t).unwrap();
        assert!((off[1] - 0.25).abs() < 1e-3);
        assert_eq!(
            node.key_ext(&p, Quality::Interactive, 0)[3..9],
            [8, 0, 0, 0, 0, 0]
        );
    }

    // TC-INT-PIPE-022: denoise.* (N04N, sau N04) không đổi key ext hay đầu ra N04.
    #[test]
    fn denoise_params_leave_n04_key_and_output() {
        let t = CancellationToken::new();
        let node = DemosaicNode::new(source(RGGB, 32, 32));
        node.first_frame.store(false, Ordering::Relaxed);
        let p = DevelopParams::default();
        let mut q = p.clone();
        q.denoise.luma = 80;
        assert_eq!(
            node.key_ext(&p, Quality::Settled, 0),
            node.key_ext(&q, Quality::Settled, 0)
        );
        assert_eq!(
            run(&node, &p, 32, Quality::Settled, 0, &t).unwrap(),
            run(&node, &q, 32, Quality::Settled, 0, &t).unwrap()
        );
    }

    /// Giai đoạn H giả bấm huỷ ở tile đầu và đếm số tile đã chạy.
    struct CancelAtH(CancellationToken, std::sync::atomic::AtomicU32);
    impl HighlightStage for CancelAtH {
        fn impl_version(&self) -> u32 {
            1
        }
        fn halo(&self, _: HlReconstruct) -> u32 {
            0
        }
        fn apply(&self, _: HlReconstruct, _: &NormMosaic<'_>, _: &mut [[f32; 3]]) {
            self.1.fetch_add(1, Ordering::Relaxed);
            self.0.cancel();
        }
    }

    // TC-UNIT-DEMOS-005: huỷ giữa các pass ⇒ Cancelled, không chạy tile kế.
    #[test]
    fn cancel_stops_within_one_pass() {
        let t = CancellationToken::new();
        let stage = Arc::new(CancelAtH(t.clone(), 0.into()));
        let node = DemosaicNode::new(source(XTRANS, 1100, 1100)).with_highlight(stage.clone());
        node.first_frame.store(false, Ordering::Relaxed);
        let p = DevelopParams::default();
        let err = run(&node, &p, 1100, Quality::Interactive, 0, &t);
        assert!(matches!(err, Err(ExecError::Cancelled)));
        assert_eq!(stage.1.load(Ordering::Relaxed), 1);
    }

    // TC-INT-PIPE-015: hết VRAM cả ở tile 256 ⇒ Oom ⇒ scheduler chạy N04 CPU + lý do degraded.
    #[test]
    fn gpu_oom_falls_back_to_cpu() {
        use crate::graph::cache::{AdapterClass, CacheBudget, MemoryNodeCache, Roi as GraphRoi};
        use crate::graph::scheduler::{RenderRequest, RequestKind, render_degrading};
        let node = DemosaicNode::new(source(RGGB, 32, 32));
        let req = RenderRequest {
            kind: RequestKind::Render,
            session_id: "s".into(),
            rev: 1,
            roi: GraphRoi {
                x: 0,
                y: 0,
                w: 32,
                h: 32,
            },
            level: 0,
            quality: Quality::Settled,
            first_dirty: None,
        };
        let cache = MemoryNodeCache::new(CacheBudget {
            gpu_bytes: 1 << 20,
            cpu_bytes: 1 << 20,
        });
        let mut tried = Vec::new();
        let (out, degraded) =
            render_degrading(
                &cache,
                &req,
                AdapterClass::Gpu,
                |r, adapter| match adapter {
                    AdapterClass::Gpu => literaw_gpu::nodes::demosaic::tile_ladder(1024, |tile| {
                        tried.push(tile);
                        None::<usize>
                    })
                    .ok_or(ExecError::Oom),
                    AdapterClass::Cpu => {
                        let t = CancellationToken::new();
                        let n = 32 >> r.level;
                        run(&node, &DevelopParams::default(), n, r.quality, r.level, &t)
                            .map(|v| v.len())
                    }
                },
            )
            .unwrap();
        assert_eq!(&tried[..3], [1024, 512, 256]);
        assert!(out > 0 && degraded.is_some());
    }

    // TC-UNIT-DEMOS-006: X-Trans partial=true ⇒ thành công; CFA không hợp lệ ⇒ Err, không panic.
    #[test]
    fn partial_and_unsupported_cfa() {
        let t = CancellationToken::new();
        let p = DevelopParams::default();
        let mut s = (*source(XTRANS, 48, 48)).clone();
        s.partial = true;
        let node = DemosaicNode::new(Arc::new(s));
        let got = spans(|| {
            run(&node, &p, 48, Quality::Export, 0, &t).unwrap();
        });
        assert_eq!(got, ["algo=HalfSize partial=true"]);

        for bad in [
            Cfa::None,
            Cfa::Bayer([[1, 1], [1, 1]]),
            Cfa::Bayer([[0, 7], [1, 2]]),
            Cfa::XTrans([[1; 6]; 6]),
        ] {
            let mut s = (*source(RGGB, 48, 48)).clone();
            s.cfa = bad.clone();
            s.black_per_cfa = vec![1000.0; bad.period() * bad.period()];
            for first in [true, false] {
                let node = DemosaicNode::new(Arc::new(s.clone()));
                node.first_frame.store(first, Ordering::Relaxed);
                let err = run(&node, &p, 48, Quality::Settled, 0, &t);
                // Half-size Bayer không đọc pha nên nhận mọi pattern 0..=2.
                if first && matches!(bad, Cfa::Bayer([[1, 1], [1, 1]])) {
                    continue;
                }
                assert!(
                    matches!(&err, Err(ExecError::Other(m)) if m == "unsupported_cfa"),
                    "{bad:?} first={first}"
                );
            }
        }
    }

    fn check_struct(module: &naga::Module, name: &str, size: usize, expect: &[(&str, usize)]) {
        let found = module
            .types
            .iter()
            .find_map(|(_, t)| match (&t.name, &t.inner) {
                (Some(n), naga::TypeInner::Struct { members, span }) if n == name => {
                    Some((members, *span))
                }
                _ => None,
            });
        let Some((members, span)) = found else {
            panic!("không thấy struct {name}");
        };
        assert_eq!(span as usize, size, "{name} span");
        assert_eq!(members.len(), expect.len(), "{name} số field");
        for (m, (en, eo)) in members.iter().zip(expect) {
            assert_eq!(m.name.as_deref(), Some(*en), "{name} tên field");
            assert_eq!(m.offset as usize, *eo, "{name}.{en} offset");
        }
    }
}
