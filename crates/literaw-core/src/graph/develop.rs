//! SPEC-P11 T-P11-19 (CHG-0085) — shared CPU Develop executor for preview and export.
//!
//! Runs wired nodes strictly in [`NODE_REGISTRY`](crate::graph::NODE_REGISTRY) topological order,
//! sharing one [`NodeCache`], one [`CancellationToken`] path, and one pre-N17 pixel chain between
//! preview (`PreviewPyramid` → RGBA8 sRGB) and tiled export ([`DevelopTileSource`] →
//! [`TileExporter`](crate::export::TileExporter)).

use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use literaw_color::icc::TargetKind;
use literaw_color::lut::CubeFile;
use literaw_gpu::nodes::demosaic::wgpu;
use rayon::prelude::*;
use tokio_util::sync::CancellationToken;
use tracing::{debug_span, field};

use crate::export::{PyrError, TileSource};
use crate::geom::GeomMap;
use crate::graph::cache::{
    CacheEntry, CacheKey, CachePayload, NodeCache, Quality, RenderCtx, Roi, cache_key,
};
use crate::graph::exec_cpu::{ExecError, NodeExec, NodeInput};
use crate::graph::graph::{PipelineGraph, Purpose};
use crate::graph::registry::{
    DenoiseNode, NodeDesc, NodeId, NodeRegistry, SharpenNode, default_registry, denoise_key_ext,
};
use crate::nodes::color_base::{ColorBaseNode, ColorBaseSource, WhiteBalanceNode};
use crate::nodes::curve::node::CurveNode;
use crate::nodes::curve::{CURVE_CONSTS, CurveResolved};
use crate::nodes::demosaic::{CfaKind, DemosaicNode, DemosaicSource};
use crate::nodes::denoise::NoiseModel;
use crate::nodes::exposure::{BaseEv, ExposureNode};
use crate::nodes::geometry::{WarpFilter, warp_cpu};
use crate::nodes::grading::GradingResolved;
use crate::nodes::grading::node::GradingNode;
use crate::nodes::hsl::HslResolved;
use crate::nodes::hsl::node::HslNode;
use crate::nodes::look::encode::InputSpace;
use crate::nodes::look::{LookResolved, key_ext as look_key_ext};
use crate::nodes::output::{BitDepth, OutputNode, OutputTarget, OutputTransform};
use crate::nodes::presence::PresenceNode;
use crate::nodes::sharpen::SharpenResolved;
use crate::nodes::tone::{TONE_CONSTS_V1, ToneNode, ToneResolved};
use crate::ops::bilateral_grid::BilateralGrid;
use crate::optics::{DistortionModel, TcaModel};
use crate::params::{
    DenoiseMode, DevelopParams, Effects, SkinProtectScope, SourceKind, WbMode, params_hash,
};
use crate::pyramid::{LinearImage, PreviewPyramid};
use crate::tiles::ExportTile;

// Warn-once bit flags (per executor instance).
const WARN_N02_VIGNETTE: u32 = 1 << 0;
const WARN_N04N_NO_MODEL: u32 = 1 << 1;
const WARN_N04N_AI_FALLBACK: u32 = 1 << 2;
const WARN_N04R_HEAL: u32 = 1 << 3;
const WARN_N05_RGB_WB: u32 = 1 << 4;
const WARN_N05_AUTO_WB: u32 = 1 << 5;
const WARN_N06_PROFILE: u32 = 1 << 6;
const WARN_N10_TILE: u32 = 1 << 7;
const WARN_N13_LUT: u32 = 1 << 8;
const WARN_N14_LOCAL: u32 = 1 << 9;
const WARN_N15_RETOUCH: u32 = 1 << 10;
const WARN_N16_EFFECTS: u32 = 1 << 11;

const MAX_OOB_CACHE: usize = 64;
const LOOK_CHUNK_PX: usize = 4096;

/// Resolves a `look.film_sim` or `look.lut_id` into a decoded LUT and its input encoding.
pub type LutLoader = Arc<dyn Fn(&str) -> Option<(Arc<CubeFile>, InputSpace)> + Send + Sync>;

/// Colour metadata of the image entering the develop chain.
#[derive(Debug, Clone)]
pub enum SourceColor {
    /// Camera-native linear RGBA (post-N04, `wb_ref` removed); runs N05 + N06.
    Raw(Arc<ColorBaseSource>),
    /// Already decoded to linear working Rec.2020 RGBA (post-N06-RGB).
    WorkingRgb,
}

impl SourceColor {
    #[must_use]
    pub const fn kind(&self) -> SourceKind {
        match self {
            Self::Raw(_) => SourceKind::Raw,
            Self::WorkingRgb => SourceKind::Rgb,
        }
    }
}

/// Image-wide inputs shared across preview and export renders of one photo.
#[derive(Clone)]
pub struct DevelopConfig {
    pub color: SourceColor,
    /// Original image long edge at L0 in pixels (used by N10 Presence).
    pub long_edge_l0: u32,
    /// Optional L0 noise model for N04N (`None` skips N04N and warns once if non-neutral).
    pub noise_model: Option<NoiseModel>,
    /// Sensor CFA pattern for N04N demosaic-aware chroma scaling (`None` for RGB).
    pub cfa: Option<CfaKind>,
    /// Optional LUT resolver for N13 (`None` skips LUTs and warns once if requested).
    pub lut_loader: Option<LutLoader>,
}

/// One preview (or full-frame CPU) render request.
pub struct PreviewRequest<'a> {
    pub params: &'a DevelopParams,
    pub map: &'a GeomMap,
    pub ctx: &'a RenderCtx,
    pub session: &'a str,
    pub level: u8,
    pub quality: Quality,
    /// Bumped whenever the pyramid pixels are replaced (e.g. half-size → full demosaic).
    pub pyramid_gen: u64,
    /// Output transform for N18; `None` defaults to sRGB 8-bit with blue-noise dither.
    pub output: Option<Arc<OutputTransform>>,
    pub cancel: &'a CancellationToken,
}

/// Tone-mapped RGBA8 sRGB preview frame (not premultiplied, alpha = 255).
#[derive(Debug, Clone)]
pub struct PreviewFrame {
    pub width: u32,
    pub height: u32,
    pub rgba8: Vec<u8>,
    /// `true` when N17 sampled outside the source image bounds (REQ-P10-14).
    pub out_of_bounds: bool,
}

/// Pixel source feeding [`DevelopTileSource`] for export.
#[derive(Clone)]
pub enum ExportSource {
    /// Post-N04 linear RGBA image (L0 full-res or a pyramid level matching `GeomMap::src_size`).
    Linear(Arc<LinearImage>),
    /// Full-res RAW mosaic demosaiced per tile ROI by `DemosaicNode` (N04).
    Raw(Arc<DemosaicSource>),
}

impl ExportSource {
    #[must_use]
    pub fn dims(&self) -> (u32, u32) {
        match self {
            Self::Linear(img) => (img.w, img.h),
            Self::Raw(src) => (src.width, src.height),
        }
    }
}

/// Shared CPU develop executor for preview and export (CHG-0085, T-P11-19).
pub struct DevelopExecutor {
    registry: &'static NodeRegistry,
    graph: PipelineGraph,
    config: DevelopConfig,
    denoise: Option<DenoiseNode>,
    denoise_ext: Vec<u8>,
    wb: Option<WhiteBalanceNode>,
    color_base: Option<ColorBaseNode>,
    color_ext: Vec<u8>,
    exposure: ExposureNode,
    exposure_ext: [u8; 16],
    tone: ToneNode,
    presence: PresenceNode,
    hsl: HslNode,
    grading: GradingNode,
    default_srgb_u8: Arc<OutputTransform>,
    cache: Arc<dyn NodeCache>,
    n17_oob: Mutex<HashMap<CacheKey, bool>>,
    warned: AtomicU32,
}

impl DevelopExecutor {
    /// Builds the executor from `config` and `cache`, compiling the DAG from `NODE_REGISTRY`.
    ///
    /// # Errors
    /// Returns [`ExecError`] if the registry DAG, Oklab tables, or default sRGB transform fail.
    pub fn new(config: DevelopConfig, cache: Arc<dyn NodeCache>) -> Result<Self, ExecError> {
        let registry = default_registry();
        let graph = PipelineGraph::build(registry, config.color.kind(), Purpose::Preview)
            .map_err(|e| ExecError::Other(e.to_string()))?;

        let (denoise, denoise_ext) = match &config.noise_model {
            Some(model) => {
                let mut ext = denoise_key_ext(model);
                ext.push(match config.cfa {
                    None => 0,
                    Some(CfaKind::Bayer) => 1,
                    Some(CfaKind::XTrans) => 2,
                });
                (Some(DenoiseNode::new(model.clone(), config.cfa)), ext)
            }
            None => (None, Vec::new()),
        };

        let (wb, color_base, color_ext, base_ev) = match &config.color {
            SourceColor::Raw(src) => {
                let mut ext = src.camera_model_hash().to_vec();
                if let Some(m) = src.wb_as_shot {
                    for v in m {
                        ext.extend_from_slice(&v.to_le_bytes());
                    }
                }
                (
                    Some(WhiteBalanceNode(Arc::clone(src))),
                    Some(ColorBaseNode(Arc::clone(src))),
                    ext,
                    src.base_ev,
                )
            }
            SourceColor::WorkingRgb => (None, None, Vec::new(), BaseEv::default()),
        };

        let mut exposure_ext = [0u8; 16];
        exposure_ext[0..4].copy_from_slice(&base_ev.dng_baseline.to_le_bytes());
        exposure_ext[4..8].copy_from_slice(&base_ev.dcp_offset.to_le_bytes());
        exposure_ext[8..12].copy_from_slice(&base_ev.profile_offset.to_le_bytes());
        exposure_ext[12..16].copy_from_slice(&base_ev.camera_table.to_le_bytes());

        let default_srgb_u8 = Arc::new(
            OutputTransform::new(
                OutputTarget {
                    kind: TargetKind::Srgb,
                    icc_hash: None,
                    bits: BitDepth::U8,
                    dither: true,
                },
                None,
            )
            .map_err(|e| ExecError::Other(e.to_string()))?,
        );

        Ok(Self {
            registry,
            graph,
            denoise,
            denoise_ext,
            wb,
            color_base,
            color_ext,
            exposure: ExposureNode(base_ev),
            exposure_ext,
            tone: ToneNode::new(),
            presence: PresenceNode::new(config.long_edge_l0),
            hsl: HslNode::new()?,
            grading: GradingNode::new()?,
            default_srgb_u8,
            config,
            cache,
            n17_oob: Mutex::new(HashMap::new()),
            warned: AtomicU32::new(0),
        })
    }

    /// Computes the source-pixel halo required by active pre-N17 nodes at L0 (for `ExportRender`).
    #[must_use]
    pub fn pre_n17_halo(&self, params: &DevelopParams) -> u32 {
        let mut halo = 0u32;
        for &id in self.graph.topo() {
            if id == NodeId("N17") {
                break;
            }
            let Some(desc) = self.registry.get(id) else {
                continue;
            };
            let active = match id.0 {
                "N04N" => {
                    self.denoise.is_some() && (params.denoise.luma > 0 || params.denoise.chroma > 0)
                }
                "N10D" => params.sharpen.amount > 0,
                _ => false,
            };
            if active {
                halo = halo.saturating_add((desc.halo_px_at_l0)(params));
            }
        }
        halo
    }

    /// Renders `req.level` of `pyramid` through the full Develop chain to RGBA8 sRGB.
    ///
    /// # Errors
    /// Returns [`ExecError`] on missing pyramid level, dimension mismatch, cancellation, or node error.
    pub fn render_preview(
        &self,
        pyramid: &PreviewPyramid,
        req: &PreviewRequest<'_>,
    ) -> Result<PreviewFrame, ExecError> {
        let level_img = pyramid
            .level(req.level)
            .ok_or_else(|| ExecError::Other(format!("pyramid level {} not resident", req.level)))?;
        self.render_linear(level_img, req)
    }

    /// Renders a post-N04 linear RGBA image (any level or L0) through the full Develop chain
    /// (pre-N17 → N17 CPU warp → N18 OutputTransform → RGBA8).
    ///
    /// # Errors
    /// Returns [`ExecError`] on dimension mismatch, cancellation, non-8-bit output transform, or
    /// node failure.
    pub fn render_linear(
        &self,
        src: &LinearImage,
        req: &PreviewRequest<'_>,
    ) -> Result<PreviewFrame, ExecError> {
        if req.cancel.is_cancelled() {
            return Err(ExecError::Cancelled);
        }
        let expected_len = (src.w as usize)
            .checked_mul(src.h as usize)
            .ok_or_else(|| ExecError::Other("source dimensions overflow".into()))?;
        if src.w == 0 || src.h == 0 || src.data.len() != expected_len {
            return Err(ExecError::Other("source LinearImage size mismatch".into()));
        }
        if (src.w, src.h) != req.map.src_size {
            return Err(ExecError::Other(format!(
                "source {}x{} does not match GeomMap src_size {:?}",
                src.w, src.h, req.map.src_size
            )));
        }
        let transform = req.output.as_ref().unwrap_or(&self.default_srgb_u8);
        if transform.params([0; 2]).out_bits != 8 {
            return Err(ExecError::Other(
                "render_preview/render_linear requires an 8-bit OutputTransform".into(),
            ));
        }

        let roi = Roi {
            x: 0,
            y: 0,
            w: src.w,
            h: src.h,
        };
        let has_lens_vignette = req
            .map
            .lens
            .as_ref()
            .is_some_and(|l| l.vignette.is_some() && l.v_vig != 0.0);
        let seed_rgba: Arc<[f32]> = Arc::from(flatten_rgba(&src.data));
        let seed_key = seed_cache_key(
            req.ctx,
            req.level,
            roi,
            req.pyramid_gen,
            b"linear",
            seed_rgba.len(),
        );
        let (pre_key, pre_entry) = self.run_pre_n17(&PreN17Args {
            params: req.params,
            ctx: req.ctx,
            session: req.session,
            roi,
            full_size: (src.w, src.h),
            level: req.level,
            quality: req.quality,
            cancel: req.cancel,
            seed_key,
            seed_rgba,
            has_lens_vignette,
            tone_grid: None,
        })?;

        self.finish_preview(req, transform, pre_key, &pre_entry, roi)
    }

    fn finish_preview(
        &self,
        req: &PreviewRequest<'_>,
        transform: &Arc<OutputTransform>,
        pre_key: CacheKey,
        pre_entry: &Arc<CacheEntry>,
        src_roi: Roi,
    ) -> Result<PreviewFrame, ExecError> {
        // N17 — Geometry warp (CPU reference).
        if req.cancel.is_cancelled() {
            return Err(ExecError::Cancelled);
        }
        let filter = match req.quality {
            Quality::Interactive => WarpFilter::Bilinear,
            Quality::Settled | Quality::Export => WarpFilter::Lanczos3,
        };
        let (out_w, out_h) = req.map.out_size;
        let out_roi = Roi {
            x: 0,
            y: 0,
            w: out_w,
            h: out_h,
        };
        let n17_desc = self
            .registry
            .get(NodeId("N17"))
            .ok_or_else(|| ExecError::Other("unregistered node N17".into()))?;
        let n17_ext = geom_map_key_ext(req.map, filter);
        let n17_key = cache_key(
            n17_desc,
            &params_hash(req.params, n17_desc.sections),
            &[pre_key],
            &n17_ext,
            out_roi,
            req.level,
            req.quality,
            req.ctx,
        );
        let (n17_entry, out_of_bounds) = self.run_n17(
            n17_key,
            req.map,
            filter,
            pre_entry,
            src_roi,
            req.level,
            req.session,
            req.cancel,
        )?;

        // N18 — Output transform.
        if req.cancel.is_cancelled() {
            return Err(ExecError::Cancelled);
        }
        let n18_desc = self
            .registry
            .get(NodeId("N18"))
            .ok_or_else(|| ExecError::Other("unregistered node N18".into()))?;
        let n18_ext = output_transform_key_ext(transform);
        let n18_key = cache_key(
            n18_desc,
            &params_hash(req.params, n18_desc.sections),
            &[n17_key],
            &n18_ext,
            out_roi,
            req.level,
            req.quality,
            req.ctx,
        );
        let n18_entry = self.run_cached_node(
            n18_desc,
            n18_key,
            req.level,
            req.session,
            req.cancel,
            || {
                OutputNode(Arc::clone(transform)).run_cpu(
                    req.params,
                    NodeInput {
                        inputs: &[Arc::clone(&n17_entry)],
                        roi: out_roi,
                        level: req.level,
                        quality: req.quality,
                        cancel: req.cancel,
                    },
                )
            },
        )?;

        if req.cancel.is_cancelled() {
            return Err(ExecError::Cancelled);
        }
        let CachePayload::CpuU16(codes) = &n18_entry.payload else {
            return Err(ExecError::Other(
                "N18 did not produce quantized codes".into(),
            ));
        };
        let mut rgba8 = Vec::with_capacity((out_w as usize) * (out_h as usize) * 4);
        for px in codes.chunks_exact(3) {
            #[allow(clippy::cast_possible_truncation)] // N18 U8 codes are clamped to 0..=255
            rgba8.extend_from_slice(&[px[0] as u8, px[1] as u8, px[2] as u8, 255]);
        }
        Ok(PreviewFrame {
            width: out_w,
            height: out_h,
            rgba8,
            out_of_bounds,
        })
    }

    /// Creates a [`DevelopTileSource`] for [`TileExporter`](crate::export::TileExporter) backed by
    /// this exact executor and node order.
    #[allow(clippy::too_many_arguments)]
    #[must_use]
    pub fn tile_source(
        self: &Arc<Self>,
        source: ExportSource,
        params: DevelopParams,
        ctx: RenderCtx,
        session: impl Into<String>,
        level: u8,
        has_lens_vignette: bool,
        cancel: CancellationToken,
    ) -> DevelopTileSource {
        DevelopTileSource {
            executor: Arc::clone(self),
            source,
            params,
            ctx,
            session: session.into(),
            level,
            has_lens_vignette,
            cancel,
            demosaic: None,
            tone_grid: None,
        }
    }

    fn warn_once(&self, bit: u32, node: &'static str, reason: &'static str) {
        if self.warned.fetch_or(bit, Ordering::Relaxed) & bit == 0 {
            tracing::warn!(node, reason, "develop node not wired");
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn run_n17(
        &self,
        key: CacheKey,
        map: &GeomMap,
        filter: WarpFilter,
        pre_entry: &Arc<CacheEntry>,
        src_roi: Roi,
        level: u8,
        session: &str,
        cancel: &CancellationToken,
    ) -> Result<(Arc<CacheEntry>, bool), ExecError> {
        let cached = self.cache.get(&key);
        let cached_oob = self
            .n17_oob
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&key)
            .copied();
        let hit = cached.is_some() && cached_oob.is_some();
        let span = debug_span!(
            "node",
            id = "N17",
            level,
            cache = if hit { "hit" } else { "miss" },
            ms = field::Empty
        );
        let _entered = span.enter();
        let start = Instant::now();
        if let (Some(entry), Some(oob)) = (cached, cached_oob) {
            span.record("ms", start.elapsed().as_secs_f64() * 1e3);
            return Ok((entry, oob));
        }
        if cancel.is_cancelled() {
            return Err(ExecError::Cancelled);
        }
        let CachePayload::Cpu(rgb) = &pre_entry.payload else {
            return Err(ExecError::Other("N17 needs f32 RGB input".into()));
        };
        let src_img = LinearImage {
            w: src_roi.w,
            h: src_roi.h,
            data: rgb
                .chunks_exact(3)
                .map(|c| [c[0], c[1], c[2], 1.0])
                .collect(),
        };
        let warped = warp_cpu(map, &src_img, filter);
        if cancel.is_cancelled() {
            return Err(ExecError::Cancelled);
        }
        let out_rgb: Arc<[f32]> = Arc::from(
            warped
                .image
                .data
                .iter()
                .flat_map(|p| [p[0], p[1], p[2]])
                .collect::<Vec<_>>(),
        );
        let bytes = size_of_val(&*out_rgb) as u64;
        let entry = CacheEntry::new(
            CachePayload::Cpu(out_rgb),
            bytes,
            NodeId("N17"),
            level,
            session.to_owned(),
        );
        let stored = self.insert_or_keep(key, entry);
        {
            let mut oob_map = self.n17_oob.lock().unwrap_or_else(PoisonError::into_inner);
            if oob_map.len() >= MAX_OOB_CACHE {
                oob_map.clear();
            }
            oob_map.insert(key, warped.out_of_bounds);
        }
        span.record("ms", start.elapsed().as_secs_f64() * 1e3);
        Ok((stored, warped.out_of_bounds))
    }

    fn run_cached_node(
        &self,
        desc: &NodeDesc,
        key: CacheKey,
        level: u8,
        session: &str,
        cancel: &CancellationToken,
        compute: impl FnOnce() -> Result<CacheEntry, ExecError>,
    ) -> Result<Arc<CacheEntry>, ExecError> {
        if cancel.is_cancelled() {
            return Err(ExecError::Cancelled);
        }
        let cached = self.cache.get(&key);
        let span = debug_span!(
            "node",
            id = desc.id.0,
            level,
            cache = if cached.is_some() { "hit" } else { "miss" },
            ms = field::Empty
        );
        let _entered = span.enter();
        let start = Instant::now();
        let entry = if let Some(entry) = cached {
            entry
        } else {
            let mut computed = compute()?;
            session.clone_into(&mut computed.session);
            self.insert_or_keep(key, computed)
        };
        span.record("ms", start.elapsed().as_secs_f64() * 1e3);
        Ok(entry)
    }

    fn insert_or_keep(&self, key: CacheKey, entry: CacheEntry) -> Arc<CacheEntry> {
        let fallback = CacheEntry {
            payload: entry.payload.clone(),
            bytes: entry.bytes,
            node: entry.node,
            level: entry.level,
            priority: entry.priority,
            session: entry.session.clone(),
        };
        self.cache
            .insert(key, entry)
            .unwrap_or_else(|_| Arc::new(fallback))
    }

    /// Runs all pixel nodes in registry topological order strictly before `N17`, returning the
    /// linear working Rec.2020 RGB output (`3` floats per pixel covering `args.roi`).
    #[allow(clippy::too_many_lines)]
    fn run_pre_n17(&self, args: &PreN17Args<'_>) -> Result<(CacheKey, Arc<CacheEntry>), ExecError> {
        self.run_until_node(args, NodeId("N17"))
    }

    /// Runs pixel nodes in registry topological order strictly before `stop_before`.
    #[allow(clippy::too_many_lines)]
    fn run_until_node(
        &self,
        args: &PreN17Args<'_>,
        stop_before: NodeId,
    ) -> Result<(CacheKey, Arc<CacheEntry>), ExecError> {
        let p = args.params;
        let is_sub_roi = args.roi.x != 0
            || args.roi.y != 0
            || args.roi.w != args.full_size.0
            || args.roi.h != args.full_size.1;

        if args.has_lens_vignette && p.lens.enable && p.lens.vignette != 0 {
            self.warn_once(
                WARN_N02_VIGNETTE,
                "N02",
                "CFA lens vignetting is not wired into post-pyramid CPU chain",
            );
        }

        let seed_bytes = size_of_val(&*args.seed_rgba) as u64;
        let seed_entry = Arc::new(CacheEntry::new(
            CachePayload::Cpu(Arc::clone(&args.seed_rgba)),
            seed_bytes,
            NodeId("N04"),
            args.level,
            args.session.to_owned(),
        ));
        let mut done: HashMap<NodeId, (CacheKey, Arc<CacheEntry>)> = HashMap::new();
        done.insert(NodeId("N04"), (args.seed_key, Arc::clone(&seed_entry)));
        let mut last = (args.seed_key, seed_entry);

        for &id in self.graph.topo() {
            if id == stop_before {
                break;
            }
            if id.0.starts_with('A') || matches!(id.0, "N00" | "N01" | "N02" | "N04") {
                continue;
            }
            if args.cancel.is_cancelled() {
                return Err(ExecError::Cancelled);
            }
            let desc = self
                .registry
                .get(id)
                .ok_or_else(|| ExecError::Other(format!("unregistered node {}", id.0)))?;

            let (mut in_keys, mut in_entries): (Vec<CacheKey>, Vec<Arc<CacheEntry>>) = desc
                .inputs
                .iter()
                .filter_map(|inp| done.get(inp))
                .map(|(k, e)| (*k, Arc::clone(e)))
                .unzip();
            if in_entries.is_empty() {
                in_keys.push(last.0);
                in_entries.push(Arc::clone(&last.1));
            }
            let prev = (in_keys[0], Arc::clone(&in_entries[0]));

            let next = match id.0 {
                "N04N" => self.step_n04n(desc, p, args, &in_keys, &in_entries, prev)?,
                "N04R" => {
                    if !p.heal.ops.is_empty() {
                        self.warn_once(WARN_N04R_HEAL, "N04R", "heal/clone/remove is not wired");
                    }
                    prev
                }
                "N05" => self.step_n05(desc, p, args, &in_keys, &in_entries)?,
                "N06" => self.step_n06(desc, p, args, &in_keys, &in_entries, prev)?,
                "N07" => self.step_n07(desc, p, args, &in_keys, &in_entries, prev)?,
                "N08" => self.step_n08(desc, p, args, &in_keys, &in_entries, prev)?,
                "N09" => self.step_n09(desc, p, args, &in_keys, &in_entries, prev)?,
                "N10" => self.step_n10(desc, p, args, is_sub_roi, &in_keys, &in_entries, prev)?,
                "N10D" => self.step_n10d(desc, p, args, &in_keys, &in_entries, prev)?,
                "N11" => self.step_n11(desc, p, args, &in_keys, &in_entries, prev)?,
                "N12" => self.step_n12(desc, p, args, &in_keys, &in_entries, prev)?,
                "N13" => self.step_n13(desc, p, args, &done, &in_keys, &in_entries, prev)?,
                "N14" => {
                    if !p.masks.is_empty() {
                        self.warn_once(
                            WARN_N14_LOCAL,
                            "N14",
                            "local mask evaluation is not wired into CPU develop chain",
                        );
                    }
                    prev
                }
                "N15" => {
                    if !p.retouch.layers.is_empty() {
                        self.warn_once(
                            WARN_N15_RETOUCH,
                            "N15",
                            "retouch layers executor is not wired",
                        );
                    }
                    prev
                }
                "N16" => {
                    if effects_non_neutral(&p.effects) {
                        self.warn_once(
                            WARN_N16_EFFECTS,
                            "N16",
                            "effects (grain/vignette/glow/halation) are not wired",
                        );
                    }
                    prev
                }
                other => {
                    return Err(ExecError::Other(format!(
                        "unexpected pre-N17 node {other} in registry"
                    )));
                }
            };

            last = (next.0, Arc::clone(&next.1));
            done.insert(id, next);
        }
        Ok(last)
    }

    fn step_n04n(
        &self,
        desc: &NodeDesc,
        p: &DevelopParams,
        args: &PreN17Args<'_>,
        in_keys: &[CacheKey],
        in_entries: &[Arc<CacheEntry>],
        prev: (CacheKey, Arc<CacheEntry>),
    ) -> Result<(CacheKey, Arc<CacheEntry>), ExecError> {
        if p.denoise.luma == 0 && p.denoise.chroma == 0 {
            return Ok(prev);
        }
        let Some(denoise) = &self.denoise else {
            self.warn_once(
                WARN_N04N_NO_MODEL,
                "N04N",
                "denoise skipped because NoiseModel was not supplied",
            );
            return Ok(prev);
        };
        if p.denoise.mode == DenoiseMode::Ai {
            self.warn_once(
                WARN_N04N_AI_FALLBACK,
                "N04N",
                "AI denoise backend is not wired; using classic denoise fallback",
            );
        }
        let key = cache_key(
            desc,
            &params_hash(p, desc.sections),
            in_keys,
            &self.denoise_ext,
            args.roi,
            args.level,
            args.quality,
            args.ctx,
        );
        let entry =
            self.run_cached_node(desc, key, args.level, args.session, args.cancel, || {
                denoise.run_cpu(p, node_input(in_entries, args))
            })?;
        Ok((key, entry))
    }

    fn step_n05(
        &self,
        desc: &NodeDesc,
        p: &DevelopParams,
        args: &PreN17Args<'_>,
        in_keys: &[CacheKey],
        in_entries: &[Arc<CacheEntry>],
    ) -> Result<(CacheKey, Arc<CacheEntry>), ExecError> {
        if let Some(wb) = &self.wb {
            if p.wb.mode == WbMode::Auto {
                self.warn_once(
                    WARN_N05_AUTO_WB,
                    "N05",
                    "auto WB statistics are not wired into ColorBaseSource; using as-shot",
                );
            }
            let key = cache_key(
                desc,
                &params_hash(p, desc.sections),
                in_keys,
                &self.color_ext,
                args.roi,
                args.level,
                args.quality,
                args.ctx,
            );
            let entry =
                self.run_cached_node(desc, key, args.level, args.session, args.cancel, || {
                    wb.run_cpu(p, node_input(in_entries, args))
                })?;
            Ok((key, entry))
        } else {
            if p.wb.mode != WbMode::AsShot {
                self.warn_once(
                    WARN_N05_RGB_WB,
                    "N05",
                    "relative WB for working-RGB sources is not wired",
                );
            }
            let key = cache_key(
                desc,
                &params_hash(p, desc.sections),
                in_keys,
                b"rgb-strip-alpha",
                args.roi,
                args.level,
                args.quality,
                args.ctx,
            );
            let entry =
                self.run_cached_node(desc, key, args.level, args.session, args.cancel, || {
                    strip_alpha_entry(desc.id, &in_entries[0], args.level)
                })?;
            Ok((key, entry))
        }
    }

    fn step_n06(
        &self,
        desc: &NodeDesc,
        p: &DevelopParams,
        args: &PreN17Args<'_>,
        in_keys: &[CacheKey],
        in_entries: &[Arc<CacheEntry>],
        prev: (CacheKey, Arc<CacheEntry>),
    ) -> Result<(CacheKey, Arc<CacheEntry>), ExecError> {
        let Some(color_base) = &self.color_base else {
            return Ok(prev);
        };
        if (p.profile.id != "vn_neutral" && p.profile.id != "camera_matrix")
            || p.profile.intensity != 100
        {
            self.warn_once(
                WARN_N06_PROFILE,
                "N06",
                "DCP/LrProfile camera profiles are not wired into ColorBaseSource; using camera matrix",
            );
        }
        let key = cache_key(
            desc,
            &params_hash(p, desc.sections),
            in_keys,
            &self.color_ext,
            args.roi,
            args.level,
            args.quality,
            args.ctx,
        );
        let entry =
            self.run_cached_node(desc, key, args.level, args.session, args.cancel, || {
                color_base.run_cpu(p, node_input(in_entries, args))
            })?;
        Ok((key, entry))
    }

    fn step_n07(
        &self,
        desc: &NodeDesc,
        p: &DevelopParams,
        args: &PreN17Args<'_>,
        in_keys: &[CacheKey],
        in_entries: &[Arc<CacheEntry>],
        prev: (CacheKey, Arc<CacheEntry>),
    ) -> Result<(CacheKey, Arc<CacheEntry>), ExecError> {
        if self.exposure.is_identity(p) {
            return Ok(prev);
        }
        let key = cache_key(
            desc,
            &params_hash(p, desc.sections),
            in_keys,
            &self.exposure_ext,
            args.roi,
            args.level,
            args.quality,
            args.ctx,
        );
        let entry =
            self.run_cached_node(desc, key, args.level, args.session, args.cancel, || {
                self.exposure.run_cpu(p, node_input(in_entries, args))
            })?;
        Ok((key, entry))
    }

    fn step_n08(
        &self,
        desc: &NodeDesc,
        p: &DevelopParams,
        args: &PreN17Args<'_>,
        in_keys: &[CacheKey],
        in_entries: &[Arc<CacheEntry>],
        prev: (CacheKey, Arc<CacheEntry>),
    ) -> Result<(CacheKey, Arc<CacheEntry>), ExecError> {
        let tone = ToneResolved::from_params(&p.tone, &TONE_CONSTS_V1);
        if tone.is_identity() {
            return Ok(prev);
        }
        if let Some((grid, grid_key)) = args.tone_grid
            && (tone.a_h != 0.0 || tone.a_s != 0.0)
        {
            let key = cache_key(
                desc,
                &params_hash(p, desc.sections),
                in_keys,
                grid_key,
                args.roi,
                args.level,
                args.quality,
                args.ctx,
            );
            let entry =
                self.run_cached_node(desc, key, args.level, args.session, args.cancel, || {
                    let CachePayload::Cpu(src) = &in_entries[0].payload else {
                        return Err(ExecError::Other("N08 needs f32 input".into()));
                    };
                    let out = self
                        .tone
                        .run_bilateral_tile(p, src, args.roi, grid, args.cancel)?;
                    let bytes = size_of_val(out.as_slice()) as u64;
                    Ok(CacheEntry::new(
                        CachePayload::Cpu(Arc::from(out)),
                        bytes,
                        desc.id,
                        args.level,
                        String::new(),
                    ))
                })?;
            return Ok((key, entry));
        }
        let key = cache_key(
            desc,
            &params_hash(p, desc.sections),
            in_keys,
            &[],
            args.roi,
            args.level,
            args.quality,
            args.ctx,
        );
        let entry =
            self.run_cached_node(desc, key, args.level, args.session, args.cancel, || {
                self.tone.run_cpu(p, node_input(in_entries, args))
            })?;
        Ok((key, entry))
    }

    fn step_n09(
        &self,
        desc: &NodeDesc,
        p: &DevelopParams,
        args: &PreN17Args<'_>,
        in_keys: &[CacheKey],
        in_entries: &[Arc<CacheEntry>],
        prev: (CacheKey, Arc<CacheEntry>),
    ) -> Result<(CacheKey, Arc<CacheEntry>), ExecError> {
        if CurveResolved::from_params(&p.curve, &CURVE_CONSTS).is_identity() {
            return Ok(prev);
        }
        let key = cache_key(
            desc,
            &params_hash(p, desc.sections),
            in_keys,
            &[],
            args.roi,
            args.level,
            args.quality,
            args.ctx,
        );
        let entry =
            self.run_cached_node(desc, key, args.level, args.session, args.cancel, || {
                CurveNode.run_cpu(p, node_input(in_entries, args))
            })?;
        Ok((key, entry))
    }

    #[allow(clippy::too_many_arguments)]
    fn step_n10(
        &self,
        desc: &NodeDesc,
        p: &DevelopParams,
        args: &PreN17Args<'_>,
        is_sub_roi: bool,
        in_keys: &[CacheKey],
        in_entries: &[Arc<CacheEntry>],
        prev: (CacheKey, Arc<CacheEntry>),
    ) -> Result<(CacheKey, Arc<CacheEntry>), ExecError> {
        if self.presence.is_identity(p) {
            return Ok(prev);
        }
        if is_sub_roi {
            self.warn_once(
                WARN_N10_TILE,
                "N10",
                "PresenceNode CPU only supports full frames; skipped on multi-tile sub-ROI",
            );
            return Ok(prev);
        }
        let ext = self.config.long_edge_l0.to_le_bytes();
        let key = cache_key(
            desc,
            &params_hash(p, desc.sections),
            in_keys,
            &ext,
            args.roi,
            args.level,
            args.quality,
            args.ctx,
        );
        let entry =
            self.run_cached_node(desc, key, args.level, args.session, args.cancel, || {
                self.presence.run_cpu(p, node_input(in_entries, args))
            })?;
        Ok((key, entry))
    }

    fn step_n10d(
        &self,
        desc: &NodeDesc,
        p: &DevelopParams,
        args: &PreN17Args<'_>,
        in_keys: &[CacheKey],
        in_entries: &[Arc<CacheEntry>],
        prev: (CacheKey, Arc<CacheEntry>),
    ) -> Result<(CacheKey, Arc<CacheEntry>), ExecError> {
        let int = |v: i16| u32::try_from(v).unwrap_or(0);
        if SharpenResolved::from_params(
            int(p.sharpen.amount),
            p.sharpen.radius,
            int(p.sharpen.detail),
            int(p.sharpen.mask),
            u32::from(args.level),
        )
        .is_none()
        {
            return Ok(prev);
        }
        let key = cache_key(
            desc,
            &params_hash(p, desc.sections),
            in_keys,
            &[],
            args.roi,
            args.level,
            args.quality,
            args.ctx,
        );
        let entry =
            self.run_cached_node(desc, key, args.level, args.session, args.cancel, || {
                SharpenNode.run_cpu(p, node_input(in_entries, args))
            })?;
        Ok((key, entry))
    }

    fn step_n11(
        &self,
        desc: &NodeDesc,
        p: &DevelopParams,
        args: &PreN17Args<'_>,
        in_keys: &[CacheKey],
        in_entries: &[Arc<CacheEntry>],
        prev: (CacheKey, Arc<CacheEntry>),
    ) -> Result<(CacheKey, Arc<CacheEntry>), ExecError> {
        let hsl = HslResolved::from_params(&p.hsl, p.vibrance, p.saturation);
        if p.vibrance == 0 && p.saturation == 0 && !hsl.has_bands() {
            return Ok(prev);
        }
        let key = cache_key(
            desc,
            &params_hash(p, desc.sections),
            in_keys,
            &[],
            args.roi,
            args.level,
            args.quality,
            args.ctx,
        );
        let entry =
            self.run_cached_node(desc, key, args.level, args.session, args.cancel, || {
                self.hsl.run_cpu(p, node_input(in_entries, args))
            })?;
        Ok((key, entry))
    }

    fn step_n12(
        &self,
        desc: &NodeDesc,
        p: &DevelopParams,
        args: &PreN17Args<'_>,
        in_keys: &[CacheKey],
        in_entries: &[Arc<CacheEntry>],
        prev: (CacheKey, Arc<CacheEntry>),
    ) -> Result<(CacheKey, Arc<CacheEntry>), ExecError> {
        if GradingResolved::from_params(&p.grading).is_identity() {
            return Ok(prev);
        }
        let key = cache_key(
            desc,
            &params_hash(p, desc.sections),
            in_keys,
            &[],
            args.roi,
            args.level,
            args.quality,
            args.ctx,
        );
        let entry =
            self.run_cached_node(desc, key, args.level, args.session, args.cancel, || {
                self.grading.run_cpu(p, node_input(in_entries, args))
            })?;
        Ok((key, entry))
    }

    #[allow(clippy::too_many_arguments)]
    fn step_n13(
        &self,
        desc: &NodeDesc,
        p: &DevelopParams,
        args: &PreN17Args<'_>,
        done: &HashMap<NodeId, (CacheKey, Arc<CacheEntry>)>,
        in_keys: &[CacheKey],
        in_entries: &[Arc<CacheEntry>],
        prev: (CacheKey, Arc<CacheEntry>),
    ) -> Result<(CacheKey, Arc<CacheEntry>), ExecError> {
        let wants_lut =
            (p.look.film_sim.is_some() || p.look.lut_id.is_some()) && p.look.amount != 0;
        let wants_color_stack =
            p.look.skin_protect_scope == SkinProtectScope::ColorStack && p.look.skin_protect > 0;
        if !wants_lut && !wants_color_stack {
            return Ok(prev);
        }
        let (resolved, missing) = LookResolved::from_look(&p.look, |id| {
            self.config.lut_loader.as_ref().and_then(|load| load(id))
        });
        if !missing.is_empty() && wants_lut {
            self.warn_once(
                WARN_N13_LUT,
                "N13",
                "requested film_sim/lut_id could not be loaded (no LUT loader or missing LUT)",
            );
        }
        if resolved.is_identity() {
            return Ok(prev);
        }
        let mut keys = in_keys.to_vec();
        let x11_entry =
            if resolved.skin_scope == SkinProtectScope::ColorStack && resolved.skin_protect > 0.0 {
                if let Some((k10d, e10d)) = done.get(&NodeId("N10D")) {
                    keys.push(*k10d);
                    Some(Arc::clone(e10d))
                } else {
                    None
                }
            } else {
                None
            };
        let ext = look_key_ext(&p.look, 0);
        let key = cache_key(
            desc,
            &params_hash(p, desc.sections),
            &keys,
            &ext,
            args.roi,
            args.level,
            args.quality,
            args.ctx,
        );
        let entry =
            self.run_cached_node(desc, key, args.level, args.session, args.cancel, || {
                let CachePayload::Cpu(src) = &in_entries[0].payload else {
                    return Err(ExecError::Other("N13 needs f32 RGB input".into()));
                };
                let x11_slice: Option<&[f32]> = x11_entry.as_ref().and_then(|e| match &e.payload {
                    CachePayload::Cpu(d) if d.len() == src.len() => Some(&**d),
                    _ => None,
                });
                let mut out = vec![0.0f32; src.len()];
                out.par_chunks_mut(LOOK_CHUNK_PX * 3)
                    .enumerate()
                    .try_for_each(|(chunk_idx, dst_chunk)| {
                        if args.cancel.is_cancelled() {
                            return Err(ExecError::Cancelled);
                        }
                        let start = chunk_idx * LOOK_CHUNK_PX * 3;
                        let src_chunk = &src[start..start + dst_chunk.len()];
                        if let Some(x11) = x11_slice {
                            let x11_chunk = &x11[start..start + dst_chunk.len()];
                            for ((dst, s), x11_px) in dst_chunk
                                .chunks_exact_mut(3)
                                .zip(src_chunk.chunks_exact(3))
                                .zip(x11_chunk.chunks_exact(3))
                            {
                                dst.copy_from_slice(&resolved.apply_with_color_stack(
                                    [s[0], s[1], s[2]],
                                    [x11_px[0], x11_px[1], x11_px[2]],
                                    None,
                                ));
                            }
                        } else {
                            for (dst, s) in
                                dst_chunk.chunks_exact_mut(3).zip(src_chunk.chunks_exact(3))
                            {
                                dst.copy_from_slice(&resolved.apply([s[0], s[1], s[2]], None));
                            }
                        }
                        Ok(())
                    })?;
                let bytes = size_of_val(out.as_slice()) as u64;
                Ok(CacheEntry::new(
                    CachePayload::Cpu(Arc::from(out)),
                    bytes,
                    desc.id,
                    args.level,
                    String::new(),
                ))
            })?;
        Ok((key, entry))
    }
}

struct PreN17Args<'a> {
    params: &'a DevelopParams,
    ctx: &'a RenderCtx,
    session: &'a str,
    roi: Roi,
    full_size: (u32, u32),
    level: u8,
    quality: Quality,
    cancel: &'a CancellationToken,
    seed_key: CacheKey,
    seed_rgba: Arc<[f32]>,
    has_lens_vignette: bool,
    tone_grid: Option<(&'a BilateralGrid, &'a [u8; 32])>,
}

fn node_input<'a>(inputs: &'a [Arc<CacheEntry>], args: &PreN17Args<'a>) -> NodeInput<'a> {
    NodeInput {
        inputs,
        roi: args.roi,
        level: args.level,
        quality: args.quality,
        cancel: args.cancel,
    }
}

fn effects_non_neutral(e: &Effects) -> bool {
    e.grain.amount != 0 || e.vignette.amount != 0 || e.glow.amount != 0 || e.halation.amount != 0
}

fn flatten_rgba(pixels: &[[f32; 4]]) -> Vec<f32> {
    let mut out = Vec::with_capacity(pixels.len() * 4);
    for px in pixels {
        out.extend_from_slice(px);
    }
    out
}

fn slice_linear_roi(img: &LinearImage, roi: Roi) -> Result<Vec<f32>, ExecError> {
    if roi.x.checked_add(roi.w).is_none_or(|e| e > img.w)
        || roi.y.checked_add(roi.h).is_none_or(|e| e > img.h)
    {
        return Err(ExecError::Other(format!(
            "tile ROI {roi:?} out of image bounds {}x{}",
            img.w, img.h
        )));
    }
    if roi.x == 0 && roi.y == 0 && roi.w == img.w && roi.h == img.h {
        return Ok(flatten_rgba(&img.data));
    }
    let mut out = Vec::with_capacity((roi.w as usize) * (roi.h as usize) * 4);
    for y in roi.y..roi.y + roi.h {
        let row_start = y as usize * img.w as usize + roi.x as usize;
        for px in &img.data[row_start..row_start + roi.w as usize] {
            out.extend_from_slice(px);
        }
    }
    Ok(out)
}

fn strip_alpha_entry(
    id: NodeId,
    src_entry: &CacheEntry,
    level: u8,
) -> Result<CacheEntry, ExecError> {
    let CachePayload::Cpu(src) = &src_entry.payload else {
        return Err(ExecError::Other("N05 needs f32 input".into()));
    };
    if !src.len().is_multiple_of(4) {
        return Err(ExecError::Other("N05 needs 4-channel RGBA input".into()));
    }
    let mut out = Vec::with_capacity(src.len() / 4 * 3);
    for px in src.chunks_exact(4) {
        out.extend_from_slice(&px[..3]);
    }
    let bytes = size_of_val(out.as_slice()) as u64;
    Ok(CacheEntry::new(
        CachePayload::Cpu(Arc::from(out)),
        bytes,
        id,
        level,
        String::new(),
    ))
}

fn seed_cache_key(
    ctx: &RenderCtx,
    level: u8,
    roi: Roi,
    pyramid_gen: u64,
    tag: &[u8],
    len: usize,
) -> CacheKey {
    let mut h = blake3::Hasher::new();
    h.update(b"develop-seed-v1");
    h.update(tag);
    h.update(ctx.source_fast_hash.as_bytes());
    h.update(ctx.decoder_version.as_bytes());
    h.update(&[level]);
    for v in [roi.x, roi.y, roi.w, roi.h] {
        h.update(&v.to_le_bytes());
    }
    h.update(&pyramid_gen.to_le_bytes());
    h.update(&(len as u64).to_le_bytes());
    CacheKey(*h.finalize().as_bytes())
}

fn geom_map_key_ext(map: &GeomMap, filter: WarpFilter) -> [u8; 32] {
    let mut h = blake3::Hasher::new();
    h.update(b"n17-geom-v1");
    h.update(&[match filter {
        WarpFilter::Bilinear => 0,
        WarpFilter::Lanczos3 => 1,
    }]);
    for v in [
        map.src_size.0,
        map.src_size.1,
        map.out_size.0,
        map.out_size.1,
    ] {
        h.update(&v.to_le_bytes());
    }
    h.update(&map.out_scale.to_le_bytes());
    for row in &map.orient.m {
        for &v in row {
            h.update(&v.to_le_bytes());
        }
    }
    for row in &map.h_inv {
        for &v in row {
            h.update(&v.to_le_bytes());
        }
    }
    for v in [
        map.crop.x,
        map.crop.y,
        map.crop.w,
        map.crop.h,
        map.crop.angle_deg,
    ] {
        h.update(&v.to_le_bytes());
    }
    if let Some(lens) = &map.lens {
        h.update(&[1]);
        for v in [lens.r_norm_px, lens.s_auto, lens.s_dist] {
            h.update(&v.to_le_bytes());
        }
        match lens.distortion {
            DistortionModel::None => {
                h.update(&[0]);
            }
            DistortionModel::Ptlens { a, b, c } => {
                h.update(&[1]);
                for v in [a, b, c] {
                    h.update(&v.to_le_bytes());
                }
            }
            DistortionModel::Poly3 { k1 } => {
                h.update(&[2]);
                h.update(&k1.to_le_bytes());
            }
            DistortionModel::Poly5 { k1, k2 } => {
                h.update(&[3]);
                for v in [k1, k2] {
                    h.update(&v.to_le_bytes());
                }
            }
        }
        match lens.tca {
            TcaModel::None => {
                h.update(&[0]);
            }
            TcaModel::Linear { k_r, k_b } => {
                h.update(&[1]);
                for v in [k_r, k_b] {
                    h.update(&v.to_le_bytes());
                }
            }
            TcaModel::Poly3 { r, b } => {
                h.update(&[2]);
                for v in r.iter().chain(&b) {
                    h.update(&v.to_le_bytes());
                }
            }
        }
    } else {
        h.update(&[0]);
    }
    *h.finalize().as_bytes()
}

fn output_transform_key_ext(transform: &OutputTransform) -> [u8; 32] {
    let params = transform.params([0; 2]);
    let mut h = blake3::Hasher::new();
    h.update(b"n18-output-v1");
    h.update(bytemuck::bytes_of(&params));
    *h.finalize().as_bytes()
}

/// [`TileSource`] backed by [`DevelopExecutor`], feeding linear working Rec.2020 RGB tiles into
/// [`TileExporter`](crate::export::TileExporter) (CHG-0085, T-P11-19).
pub struct DevelopTileSource {
    executor: Arc<DevelopExecutor>,
    source: ExportSource,
    params: DevelopParams,
    ctx: RenderCtx,
    session: String,
    level: u8,
    has_lens_vignette: bool,
    cancel: CancellationToken,
    demosaic: Option<DemosaicNode>,
    tone_grid: Option<(Arc<BilateralGrid>, [u8; 32])>,
}

impl DevelopTileSource {
    /// Required pre-N17 halo in source pixels at L0 for `ExportRender::pre_n17_halo`.
    #[must_use]
    pub fn pre_n17_halo(&self) -> u32 {
        self.executor.pre_n17_halo(&self.params)
    }

    fn extract_roi(&mut self, roi: Roi) -> Result<Arc<[f32]>, ExecError> {
        match &self.source {
            ExportSource::Linear(img) => Ok(Arc::from(slice_linear_roi(img, roi)?)),
            ExportSource::Raw(raw) => {
                let demosaic = self.demosaic.get_or_insert_with(|| {
                    let node = DemosaicNode::new(Arc::clone(raw));
                    // DemosaicNode uses half-size on its first call; prime past first_frame so
                    // export tiles always run full-resolution demosaic.
                    let prime_side = match raw.cfa {
                        crate::nodes::demosaic::pad::Cfa::XTrans(_) => 3,
                        _ => 2,
                    };
                    if raw.width >= prime_side && raw.height >= prime_side {
                        let dummy = CancellationToken::new();
                        let _ = node.run_cpu(
                            &self.params,
                            NodeInput {
                                inputs: &[],
                                roi: Roi {
                                    x: 0,
                                    y: 0,
                                    w: prime_side,
                                    h: prime_side,
                                },
                                level: 0,
                                quality: Quality::Export,
                                cancel: &dummy,
                            },
                        );
                    }
                    node
                });
                let entry = demosaic.run_cpu(
                    &self.params,
                    NodeInput {
                        inputs: &[],
                        roi,
                        level: self.level,
                        quality: Quality::Export,
                        cancel: &self.cancel,
                    },
                )?;
                match entry.payload {
                    CachePayload::Cpu(data) => Ok(data),
                    _ => Err(ExecError::Other("N04 did not return f32 RGBA".into())),
                }
            }
        }
    }

    fn source_tag(&self) -> Vec<u8> {
        match &self.source {
            ExportSource::Linear(_) => b"export-linear".to_vec(),
            ExportSource::Raw(_) => {
                let mut tag = b"export-raw".to_vec();
                if let Some(n04) = self.executor.registry.get(NodeId("N04")) {
                    tag.extend_from_slice(&params_hash(&self.params, n04.sections));
                }
                tag
            }
        }
    }

    fn ensure_tone_grid(&mut self) -> Result<(), ExecError> {
        if self.tone_grid.is_some() {
            return Ok(());
        }
        let full = self.source.dims();
        let full_roi = Roi {
            x: 0,
            y: 0,
            w: full.0,
            h: full.1,
        };
        let seed_rgba = self.extract_roi(full_roi)?;
        let mut tag = self.source_tag();
        tag.extend_from_slice(b"-tone-grid");
        let seed_key = seed_cache_key(&self.ctx, self.level, full_roi, 0, &tag, seed_rgba.len());
        let (n07_key, n07_entry) = self.executor.run_until_node(
            &PreN17Args {
                params: &self.params,
                ctx: &self.ctx,
                session: &self.session,
                roi: full_roi,
                full_size: full,
                level: self.level,
                quality: Quality::Export,
                cancel: &self.cancel,
                seed_key,
                seed_rgba,
                has_lens_vignette: self.has_lens_vignette,
                tone_grid: None,
            },
            NodeId("N08"),
        )?;
        let CachePayload::Cpu(rgb) = &n07_entry.payload else {
            return Err(ExecError::Other("N07 did not return f32 RGB".into()));
        };
        let grid = self.executor.tone.prepare_bilateral_grid(
            rgb,
            full.0,
            full.1,
            self.level,
            &self.cancel,
        )?;
        let mut h = blake3::Hasher::new();
        h.update(b"n08-bilateral-tile-v1");
        h.update(&n07_key.0);
        h.update(&full.0.to_le_bytes());
        h.update(&full.1.to_le_bytes());
        self.tone_grid = Some((grid, *h.finalize().as_bytes()));
        Ok(())
    }
}

impl TileSource for DevelopTileSource {
    fn encode(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _enc: &mut wgpu::CommandEncoder,
        tile: &ExportTile,
    ) -> Result<wgpu::Texture, PyrError> {
        if self.cancel.is_cancelled() {
            return Err(PyrError::Cancelled);
        }
        let roi = tile.source_roi;
        let full = self.source.dims();
        let is_sub_roi = roi.x != 0 || roi.y != 0 || roi.w != full.0 || roi.h != full.1;
        let tone = ToneResolved::from_params(&self.params.tone, &TONE_CONSTS_V1);
        if is_sub_roi && (tone.a_h != 0.0 || tone.a_s != 0.0) {
            self.ensure_tone_grid().map_err(exec_to_pyr)?;
        }

        let seed_rgba = self.extract_roi(roi).map_err(exec_to_pyr)?;
        let tag = self.source_tag();
        let seed_key = seed_cache_key(&self.ctx, self.level, roi, 0, &tag, seed_rgba.len());
        let tone_grid_ref = self
            .tone_grid
            .as_ref()
            .map(|(grid, key)| (grid.as_ref(), key));
        let (_, pre_entry) = self
            .executor
            .run_pre_n17(&PreN17Args {
                params: &self.params,
                ctx: &self.ctx,
                session: &self.session,
                roi,
                full_size: full,
                level: self.level,
                quality: Quality::Export,
                cancel: &self.cancel,
                seed_key,
                seed_rgba,
                has_lens_vignette: self.has_lens_vignette,
                tone_grid: tone_grid_ref,
            })
            .map_err(exec_to_pyr)?;

        if self.cancel.is_cancelled() {
            return Err(PyrError::Cancelled);
        }
        let CachePayload::Cpu(rgb) = &pre_entry.payload else {
            return Err(PyrError::Render("pre-N17 output is not f32 RGB".into()));
        };
        let expected = (roi.w as usize) * (roi.h as usize) * 3;
        if rgb.len() != expected {
            return Err(PyrError::Render(format!(
                "pre-N17 output len {} does not match {}x{} RGB",
                rgb.len(),
                roi.w,
                roi.h
            )));
        }

        let mut rgba = Vec::with_capacity((roi.w as usize) * (roi.h as usize));
        for px in rgb.chunks_exact(3) {
            rgba.push([px[0], px[1], px[2], 1.0_f32]);
        }
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("develop pre-n17 tile"),
            size: wgpu::Extent3d {
                width: roi.w,
                height: roi.h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        queue.write_texture(
            tex.as_image_copy(),
            bytemuck::cast_slice(&rgba),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(roi.w * 16),
                rows_per_image: None,
            },
            tex.size(),
        );
        Ok(tex)
    }
}

fn exec_to_pyr(err: ExecError) -> PyrError {
    match err {
        ExecError::Cancelled => PyrError::Cancelled,
        ExecError::Oom => PyrError::OutOfMemory,
        ExecError::DeviceLost => PyrError::DeviceLost,
        ExecError::Other(msg) => PyrError::Render(msg),
    }
}
