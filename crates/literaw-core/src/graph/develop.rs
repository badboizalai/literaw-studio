//! SPEC-P11 T-P11-19 (CHG-0085) — shared CPU Develop executor for preview and export.
//!
//! Runs wired nodes strictly in [`NODE_REGISTRY`](crate::graph::NODE_REGISTRY) topological order,
//! sharing one [`NodeCache`], one [`CancellationToken`] path, and one pre-N17 pixel chain between
//! preview (`PreviewPyramid` → RGBA8 sRGB) and tiled export ([`DevelopTileSource`] →
//! [`TileExporter`](crate::export::TileExporter)).

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use literaw_ai::face::{FaceSet, RectN, match_faces};
use literaw_ai::parsing::{ParseError, signed_distance_polygon};
use literaw_color::drt::{DRT_V1, inverse as drt_inverse};
use literaw_color::icc::TargetKind;
use literaw_color::lut::CubeFile;
use literaw_color::oklab::OklabWork;
use literaw_gpu::develop::{
    DevelopError, DevelopFrame, DevelopGpu, DevelopWorking, ExportGrids, PresenceStage, ToneStage,
    Uniform,
};
use literaw_gpu::megapass::{GRADING_PARAMS_SIZE, HSL_PARAMS_SIZE};
use literaw_gpu::nodes::demosaic::wgpu;
use literaw_gpu::nodes::effects::{EffectsL3Source, EffectsLightStage};
use literaw_retouch::blemish::{BlemishLayerParams, DarkCircleParams};
use literaw_retouch::features::{
    CapHit, DecodedFeatureLayer, EyeEnhancer, EyeInput, FeatureError, FeatureMasks, IrisCircle,
    LipColorer, LipInput, TeethInput, TeethWhitener, decode_layer,
    metrics::{CapActivity, FeatureCrop as ObservationCrop},
    stats::{FeatureStatsKey, PrepareError, PreparedFeatures, prepare},
    vessel::vesselness_from_bits,
};
use literaw_retouch::skin::{
    SkinLayer, decode_layer as decode_skin_layer,
    metrics::{SkinMetrics, measurement_level},
};
use literaw_retouch::tone::{IMPL_VERSION as TONE_IMPL_VERSION, decode_layer as decode_tone_layer};
use rayon::prelude::*;
use tokio_util::sync::CancellationToken;
use tracing::{debug_span, field};

use crate::analysis::mask_refine::{
    BaseImage, FaceId, MaskClass, MaskRefine, MaskSet, NeutralGuide, SourceLevels,
};
use crate::export::{PyrError, TileSource};
use crate::geom::{GeomConsts, GeomMap, Orientation, VignetteParamsGpu, WarpParamsGpu};
use crate::graph::cache::{
    AdapterClass, CacheEntry, CacheKey, CachePayload, NodeCache, Quality, RenderCtx, Roi, cache_key,
};
use crate::graph::exec_cpu::{ExecError, ExecRequest, NodeExec, NodeInput};
use crate::graph::graph::{PipelineGraph, Purpose};
use crate::graph::registry::{
    DenoiseNode, NodeDesc, NodeId, NodeRegistry, SharpenNode, default_registry, denoise_key_ext,
};
use crate::mask::{
    cache::MaskCache,
    coord::{CoordMap, RenderRegion},
    eval::{LastStrokes, MaskEvaluator, misses_ai_plane, reads_pixels, uses_ai},
    feather::FeatherPlan,
    refine::finish,
    stroke::GuideSource,
};
use crate::nodes::color_base::{
    ColorBaseNode, ColorBaseSource, ProfileLoader, ProfileResolveError, ResolvedProfile,
    WhiteBalanceNode,
};
use crate::nodes::curve::node::CurveNode;
use crate::nodes::curve::{CURVE_CONSTS, CurveResolved};
use crate::nodes::demosaic::pad::Cfa;
use crate::nodes::demosaic::{CfaKind, DemosaicNode, DemosaicSource, resolve_algo};
use crate::nodes::denoise::{DenoiseResolved, NoiseModel, run_denoise};
use crate::nodes::effects::global::{
    GLOBAL_LEVEL as EFFECTS_GLOBAL_LEVEL, gpu_light_stage, light_extra_key, light_params_digest,
    prepare_n16_light_lazy,
};
use crate::nodes::effects::{
    EffectsView, ViewCache, cpu_ref, has_light_effects, has_pixel_effects,
};
use crate::nodes::exposure::{BaseEv, ExposureNode, ExposureResolved};
use crate::nodes::geometry::{WarpFilter, warp_cpu};
use crate::nodes::grading::masks::GRADING_CONSTS;
use crate::nodes::grading::node::GradingNode;
use crate::nodes::grading::{GradingParamsGpu, GradingResolved};
use crate::nodes::hsl::bands::{BandCenters, HSL_CONSTS};
use crate::nodes::hsl::node::HslNode;
use crate::nodes::hsl::{HslParamsGpu, HslResolved};
use crate::nodes::local::{LocalInputs, LocalNode, LocalPlan, decode_masks, exec_error};
use crate::nodes::look::LookResolved;
use crate::nodes::look::encode::InputSpace;
use crate::nodes::n04r_heal::{HealPatchCache, HealPlan, PatchSet, remove_unavailable};
use crate::nodes::output::{BitDepth, OutputNode, OutputTarget, OutputTransform};
use crate::nodes::presence::dehaze::analysis_level;
use crate::nodes::presence::{
    DehazePrepared, PRESENCE_CONSTS_V1, PresenceNode, PresenceParamsGpu, PresencePrepared,
    PresenceResolved, SKIN_BAND_V1,
};
use crate::nodes::retouch::blemish::{BlemishEdit, BlemishNode, PreparedBlemishStack};
use crate::nodes::retouch::dark_circle::{DarkCircleEdit, DarkCircleNode, PreparedDarkCircle};
use crate::nodes::retouch::liquify::{LiquifyWarp, WarpFilter as LiquifyFilter};
use crate::nodes::retouch::skin::{
    PreparedSkin, SkinEdit, SkinError, SkinInputs, SkinNode, SkinTarget, face_canonical_roi,
};
use crate::nodes::retouch::tone::{
    PreparedTone, ToneEdit, ToneInputs, ToneNode as SkinToneNode, tone_canonical_roi,
};
use crate::nodes::sharpen::{SharpenParamsGpu, SharpenResolved};
use crate::nodes::tone::{GREY, TONE_CONSTS_V1, ToneNode, ToneParamsGpu, ToneResolved, Y_REC2020};
use crate::nodes::wb::WbResolved;
use crate::ops::{bilateral_grid::BilateralGrid, pyramid::Plane};
use crate::optics::{DistortionModel, TcaModel};
use crate::params::mask::{LocalAdjust, Mask};
use crate::params::{
    DenoiseMode, DevelopParams, Effects, HlReconstruct, Look, SkinProtectScope, SourceKind, WbMode,
    params_hash,
};
use crate::pyramid::{LinearImage, PreviewPyramid};
use crate::tiles::global::{GlobalData, GlobalPasses};
use crate::tiles::inverse_map::expand_and_clamp;
use crate::tiles::{ExportTile, OpSourceRegion};

// Warn-once bit flags (per executor instance).
const WARN_N02_VIGNETTE: u32 = 1 << 0;
const WARN_N04N_NO_MODEL: u32 = 1 << 1;
const WARN_N04N_AI_FALLBACK: u32 = 1 << 2;
const WARN_N05_RGB_WB: u32 = 1 << 4;
const WARN_N05_AUTO_WB: u32 = 1 << 5;
const WARN_N06_PROFILE: u32 = 1 << 6;
const WARN_N13_LUT: u32 = 1 << 8;
const WARN_N14_AI: u32 = 1 << 9;
const WARN_N15_RETOUCH: u32 = 1 << 10;
/// `ResolvedContext.max_delta_l` without a context profile.
const DEFAULT_MAX_DELTA_L: f32 = 8.0;
const WARN_N16_EFFECTS: u32 = 1 << 11;
const WARN_N14_NOISE: u32 = 1 << 12;

const MAX_OOB_CACHE: usize = 64;
const LOOK_CHUNK_PX: usize = 4096;
const FEATURE_IMPL_VERSION: u32 = 1;

/// Resolves a `look.film_sim` or `look.lut_id` into a decoded LUT and its input encoding.
pub type LutLoader = Arc<dyn Fn(&str) -> Option<(Arc<CubeFile>, InputSpace)> + Send + Sync>;

// One short-lived value per render, so the size difference costs nothing.
#[allow(clippy::large_enum_variant)]
enum ProfileLookup {
    Resolved(Option<ResolvedProfile>),
    Missing,
}

fn color_key_ext(base_ext: &[u8], profile: Option<&ResolvedProfile>) -> Vec<u8> {
    let Some(pr) = profile else {
        return base_ext.to_vec();
    };
    let mut out = Vec::with_capacity(base_ext.len() + pr.data_hash.len());
    out.extend_from_slice(base_ext);
    out.extend_from_slice(&pr.data_hash);
    out
}

const fn effective_base_ev(base: BaseEv, profile: Option<&ResolvedProfile>) -> BaseEv {
    match profile {
        Some(pr) => base.with_profile_offsets(pr.dcp_ev_offset, pr.profile_ev_offset),
        None => base,
    }
}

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
    /// Optional N13 LUT resolver for renders without an already resolved look.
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

/// Renders full-size N04 including stage H: the seed of the settled preview levels and of export.
/// `quality` and `level` select the algorithm (REQ-P03-08); the result is always L0.
///
/// # Errors
/// Returns [`ExecError`] if demosaic fails, the request is cancelled or `node` is still on its
/// half-size opening frame.
pub fn demosaic_l0(
    node: &DemosaicNode,
    params: &DevelopParams,
    quality: Quality,
    level: u8,
    cancel: &CancellationToken,
) -> Result<LinearImage, ExecError> {
    let (w, h) = (node.source().width, node.source().height);
    let input = NodeInput {
        inputs: &[],
        roi: Roi { x: 0, y: 0, w, h },
        level,
        quality,
        cancel,
    };
    let (data, _) = node.render_rgba(params, &input)?;
    if data.len() != w as usize * h as usize {
        return Err(ExecError::Other("N04 is not full size".into()));
    }
    Ok(LinearImage { w, h, data })
}

/// Attempts an L0 GPU seed with the same algorithm and highlight stage as [`demosaic_l0`].
/// An unavailable GPU result leaves the caller free to run the CPU seed.
///
/// # Errors
/// Returns an error for invalid RAW data or cancellation.
pub fn demosaic_l0_gpu(
    node: &DemosaicNode,
    params: &DevelopParams,
    quality: Quality,
    level: u8,
    cancel: &CancellationToken,
    gpu: &DevelopGpu,
) -> Result<Option<LinearImage>, ExecError> {
    let (w, h) = (node.source().width, node.source().height);
    let input = NodeInput {
        inputs: &[],
        roi: Roi { x: 0, y: 0, w, h },
        level,
        quality,
        cancel,
    };
    Ok(node
        .render_l0_gpu(params, &input, gpu)?
        .map(|data| LinearImage { w, h, data }))
}

/// Names the result of [`demosaic_l0`] and what is prepared from it (pyramid, noise estimate).
/// It holds the resolved algorithm, so requests that resolve to the same one share the seed.
#[must_use]
pub fn demosaic_seed_key(
    ctx: &RenderCtx,
    node: &DemosaicNode,
    params: &DevelopParams,
    quality: Quality,
    level: u8,
) -> [u8; 32] {
    let source = node.source();
    let mut hash = blake3::Hasher::new();
    hash.update(b"n04-seed-v2");
    if ctx.adapter == AdapterClass::Gpu {
        hash.update(b"gpu");
    }
    hash.update(ctx.source_fast_hash.as_bytes());
    hash.update(ctx.decoder_version.as_bytes());
    hash.update(bytemuck::bytes_of(&[source.width, source.height]));
    hash.update(bytemuck::bytes_of(&source.wb_ref));
    match &source.cfa {
        Cfa::Bayer(pattern) => hash.update(pattern.as_flattened()),
        Cfa::XTrans(pattern) => hash.update(pattern.as_flattened()),
        Cfa::None => hash.update(&[]),
    };
    if let Some(vignette) = node.vignette() {
        // Preview rescales the radius from its level size; ignore the float rounding.
        hash.update(bytemuck::bytes_of(&VignetteParamsGpu {
            r_norm: vignette.r_norm.round(),
            ..*vignette
        }));
    }
    hash.update(&node.key_ext(params, quality, level));
    *hash.finalize().as_bytes()
}

/// Cache key and RGBA pixels of a node output.
pub type KeyedRgba = (CacheKey, Arc<[f32]>);

/// M03 geometry in L0 source coordinates, aligned with the Develop input before N17.
/// The source rectangle bounds the eye, teeth and lip masks, including their soft edges.
#[derive(Clone)]
pub struct FeatureFace {
    pub id: FaceId,
    pub source_roi: Roi,
    pub iod_px: f32,
    pub irises: Vec<IrisCircle>,
    pub lips_outer: Vec<[f32; 2]>,
}

/// Immutable A04 inputs for the photo bound to one Develop executor. The key covers
/// the masks, their alignment, the guide and the resolved face geometry.
#[derive(Clone)]
pub struct FeatureAnalysis {
    pub key: [u8; 32],
    pub source_size_l0: [u32; 2],
    pub coords: Arc<dyn CoordMap>,
    pub guide: Arc<dyn GuideSource>,
    pub masks: Arc<MaskSet>,
    /// Faces with usable landmark geometry. Omit faces rejected by analysis.
    pub faces: Vec<FeatureFace>,
}

/// Measured skin and the input crops for the feature meter of the current params.
#[derive(Default)]
pub struct RetouchObservation {
    pub skin: Vec<SkinMetrics>,
    pub features: HashMap<FaceId, ObservationCrop>,
}

/// Shared CPU develop executor for preview and export (CHG-0085, T-P11-19).
pub struct DevelopExecutor {
    registry: &'static NodeRegistry,
    graph: PipelineGraph,
    config: DevelopConfig,
    denoise: Option<DenoiseNode>,
    denoise_ext: Vec<u8>,
    heal_cache: HealPatchCache,
    color_ext: Vec<u8>,
    /// The camera data with the Auto WB estimate as its neutral, and its cache key ext.
    auto_color: Option<(Arc<ColorBaseSource>, Vec<u8>)>,
    profile_loader: Option<ProfileLoader>,
    exposure: ExposureNode,
    tone: ToneNode,
    presence: PresenceNode,
    hsl: HslNode,
    grading: GradingNode,
    blemish: BlemishNode,
    dark_circle: DarkCircleNode,
    skin: SkinNode,
    skin_tone: SkinToneNode,
    max_delta_l: f32,
    default_srgb_u8: Arc<OutputTransform>,
    cache: Arc<dyn NodeCache>,
    n17_oob: Mutex<HashMap<CacheKey, bool>>,
    effects_views: ViewCache,
    effects_global: Mutex<GlobalPasses<LinearImage>>,
    effects_light_preps: AtomicU64,
    fx_light: bool,
    feature_analysis: Option<FeatureAnalysis>,
    scene_masks: HashMap<String, Arc<MaskSet>>,
    faces: Option<Arc<FaceSet>>,
    feature_stats: Mutex<HashMap<(FaceId, u8), Arc<PreparedFeatures>>>,
    liquify: Option<([u8; 32], LiquifyWarp)>,
    last_strokes: LastStrokes,
    warned: AtomicU32,
}

impl DevelopExecutor {
    /// Builds the executor from `config` and `cache`, compiling the DAG from `NODE_REGISTRY`.
    ///
    /// # Errors
    /// Returns [`ExecError`] if the registry DAG, Oklab tables, or default sRGB transform fail.
    pub fn new(mut config: DevelopConfig, cache: Arc<dyn NodeCache>) -> Result<Self, ExecError> {
        let registry = default_registry();
        let graph = PipelineGraph::build(registry, config.color.kind(), Purpose::Preview)
            .map_err(|e| ExecError::Other(e.to_string()))?;

        let (color_ext, base_ev) = match &config.color {
            SourceColor::Raw(src) => {
                let mut ext = src.camera_model_hash().to_vec();
                if let Some(m) = src.wb_as_shot {
                    for v in m {
                        ext.extend_from_slice(&v.to_le_bytes());
                    }
                }
                (ext, src.base_ev)
            }
            SourceColor::WorkingRgb => (Vec::new(), BaseEv::default()),
        };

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

        let model = config.noise_model.take();
        let mut executor = Self {
            registry,
            graph,
            denoise: None,
            denoise_ext: Vec::new(),
            heal_cache: HealPatchCache::default(),
            color_ext,
            auto_color: None,
            profile_loader: None,
            exposure: ExposureNode(base_ev),
            tone: ToneNode::new(),
            presence: PresenceNode::new(config.long_edge_l0),
            hsl: HslNode::new()?,
            grading: GradingNode::new()?,
            blemish: BlemishNode::default(),
            dark_circle: DarkCircleNode::default(),
            skin: SkinNode::default(),
            skin_tone: SkinToneNode::default(),
            max_delta_l: DEFAULT_MAX_DELTA_L,
            default_srgb_u8,
            config,
            cache,
            n17_oob: Mutex::new(HashMap::new()),
            effects_views: ViewCache::default(),
            effects_global: Mutex::new(GlobalPasses::default()),
            effects_light_preps: AtomicU64::new(0),
            fx_light: false,
            feature_analysis: None,
            scene_masks: HashMap::new(),
            faces: None,
            feature_stats: Mutex::new(HashMap::new()),
            liquify: None,
            last_strokes: LastStrokes::default(),
            warned: AtomicU32::new(0),
        };
        if let Some(model) = model {
            executor.set_noise_model(model);
        }
        Ok(executor)
    }

    /// Installs the L0 estimate for the current seed. N04N cache keys include the new model.
    pub fn set_noise_model(&mut self, model: NoiseModel) {
        let cfa = self.config.cfa;
        let mut ext = denoise_key_ext(&model);
        ext.push(match cfa {
            None => 0,
            Some(CfaKind::Bayer) => 1,
            Some(CfaKind::XTrans) => 2,
        });
        self.denoise_ext = ext;
        self.config.noise_model = Some(model.clone());
        self.denoise = Some(DenoiseNode::new(model, cfa));
    }

    /// Installs the Auto WB estimate of the image ([`crate::stats::awb::seed_auto_wb`]), which
    /// N05 and N06 use while `wb.mode = auto`. Without one that mode renders as-shot.
    pub fn set_auto_wb(&mut self, auto: Option<WbResolved>) {
        let SourceColor::Raw(src) = &self.config.color else {
            return;
        };
        self.auto_color = auto.map(|auto| {
            let mut ext = self.color_ext.clone();
            ext.extend_from_slice(b"auto");
            ext.extend_from_slice(bytemuck::bytes_of(&auto.mul));
            // `wb::resolve` without statistics takes the neutral from `wb_as_shot`.
            let source = ColorBaseSource {
                wb_as_shot: Some(auto.mul),
                ..ColorBaseSource::clone(src)
            };
            (Arc::new(source), ext)
        });
    }

    /// Attaches a local camera profile resolver for N06/N07 (`camera_matrix`, `vn_neutral`,
    /// `.lrprofile.json`, `dcp:<hash>`).
    #[must_use]
    pub fn with_profile_loader(mut self, loader: ProfileLoader) -> Self {
        self.profile_loader = Some(loader);
        self
    }

    /// Replaces the local camera profile resolver for N06/N07.
    pub fn set_profile_loader(&mut self, loader: Option<ProfileLoader>) {
        self.profile_loader = loader;
    }

    fn lookup_profile(&self, p: &DevelopParams) -> Result<ProfileLookup, ExecError> {
        let id = p.profile.id.as_str();
        let is_default_builtin = matches!(id, "vn_neutral" | "camera_matrix");
        if let Some(loader) = &self.profile_loader {
            match loader(id) {
                Ok(resolved) => return Ok(ProfileLookup::Resolved(Some(resolved))),
                Err(ProfileResolveError::NotFound(_)) if is_default_builtin => {
                    return Ok(ProfileLookup::Resolved(None));
                }
                Err(ProfileResolveError::NotFound(_)) => return Ok(ProfileLookup::Missing),
                Err(ProfileResolveError::Invalid(err)) => {
                    return Err(ExecError::Other(err.to_string()));
                }
            }
        }
        if is_default_builtin {
            Ok(ProfileLookup::Resolved(None))
        } else {
            Ok(ProfileLookup::Missing)
        }
    }

    /// Returns the image's [`ColorBaseSource`] with `p.profile.id`'s matrix and base-EV overrides
    /// applied, or `None` for a `WorkingRgb` source.
    ///
    /// # Errors
    /// Returns [`ExecError`] if the referenced profile file is invalid or corrupt.
    pub fn effective_color_source(
        &self,
        p: &DevelopParams,
    ) -> Result<Option<ColorBaseSource>, ExecError> {
        let SourceColor::Raw(src) = &self.config.color else {
            return Ok(None);
        };
        let profile = match self.lookup_profile(p)? {
            ProfileLookup::Resolved(profile) => profile,
            ProfileLookup::Missing => None,
        };
        Ok(Some(src.with_profile(profile.as_ref())))
    }

    /// Camera data and key ext of N05/N06 for `p`; `None` for a working-RGB source.
    fn color_for(&self, p: &DevelopParams) -> Option<(&Arc<ColorBaseSource>, &[u8])> {
        let SourceColor::Raw(src) = &self.config.color else {
            return None;
        };
        match &self.auto_color {
            Some((auto, ext)) if p.wb.mode == WbMode::Auto => Some((auto, ext)),
            _ => Some((src, &self.color_ext)),
        }
    }

    /// Attaches A04 masks and M03 geometry to the shared preview/export executor.
    #[must_use]
    pub fn with_feature_analysis(mut self, analysis: FeatureAnalysis) -> Self {
        self.set_feature_analysis(analysis);
        self
    }

    /// Installs analysis results that arrive after the image was opened. The keys of the nodes
    /// that read them include `analysis.key`, so the next render picks them up.
    pub fn set_feature_analysis(&mut self, analysis: FeatureAnalysis) {
        self.feature_analysis = Some(analysis);
        self.feature_stats = Mutex::new(HashMap::new());
    }

    /// Supplies A05 results by the digest persisted in each mask reference.
    pub fn set_scene_masks(&mut self, masks: HashMap<String, Arc<MaskSet>>) {
        self.scene_masks = masks;
    }

    /// Whether an active mask depends on a plane this executor cannot render.
    #[must_use]
    pub fn missing_ai_masks(&self, params: &DevelopParams) -> bool {
        decode_masks(params).map_or(true, |masks| {
            masks.iter().any(|m| {
                m.enabled
                    && m.opacity > 0
                    && m.adjust != LocalAdjust::default()
                    && misses_ai_plane(m, self.feature_analysis.as_ref(), &self.scene_masks)
            })
        })
    }

    /// Attaches M03 face geometry (`FaceSet`) to the shared preview/export executor.
    #[must_use]
    pub fn with_face_set(mut self, faces: Arc<FaceSet>) -> Self {
        self.set_face_set(faces);
        self
    }

    /// Installs M03 face geometry (`FaceSet`) for N15 retouch layers.
    pub fn set_face_set(&mut self, faces: Arc<FaceSet>) {
        self.faces = Some(faces);
    }

    /// Sets `ResolvedContext.max_delta_l` of the image, which caps `skin_tone` (REQ-R03-08).
    /// Preview, export and metrics of one image must use the same value.
    pub fn set_max_delta_l(&mut self, max_delta_l: f32) {
        self.max_delta_l = max_delta_l;
    }

    /// Drops an invalidated image analysis before rendering the next generation.
    pub fn clear_retouch_analysis(&mut self) {
        self.faces = None;
        self.feature_analysis = None;
        self.feature_stats = Mutex::new(HashMap::new());
    }

    /// Whether `params` contains any R01 skin retouch layer (`skin_smooth` or `dnb_manual`).
    #[must_use]
    pub fn has_skin_layers(params: &DevelopParams) -> bool {
        params.retouch.layers.iter().any(is_skin_layer)
    }

    /// Whether `params` contains any R02 retouch layer (`blemish` or `dark_circle`).
    #[must_use]
    pub fn has_r02_layers(params: &DevelopParams) -> bool {
        params.retouch.layers.iter().any(is_r02_layer)
    }

    /// Whether `params` needs the N15 multi-level skin/retouch context (R01, R02 or R03).
    #[must_use]
    pub fn needs_skin_context(params: &DevelopParams) -> bool {
        params.retouch.layers.iter().any(is_skin_stack_layer)
    }

    /// Whether `params.retouch.layers` contains any layer that the executor cannot render yet:
    /// unsupported retouch types, malformed R01/R02/R03 layers, or layers of these requiring AI
    /// analysis when `has_analysis` is `false`. Legacy R03 layers are identity, so they pass.
    #[must_use]
    pub fn has_unsupported_retouch(params: &DevelopParams, has_analysis: bool) -> bool {
        let masks = decode_masks(params).ok();
        params.retouch.layers.iter().any(|layer| {
            if is_blemish_layer(layer) {
                let Ok(parsed) =
                    serde_json::from_value::<BlemishLayerParams>(layer["params"].clone())
                else {
                    return true;
                };
                return parsed.validate().is_err() || !has_analysis;
            }
            if is_dark_circle_layer(layer) {
                let Ok(parsed) =
                    serde_json::from_value::<DarkCircleParams>(layer["params"].clone())
                else {
                    return true;
                };
                return parsed.validate().is_err() || !has_analysis;
            }
            if is_r03_layer(layer) {
                return decode_tone_layer(layer)
                    .map_or(true, |decoded| decoded.is_some() && !has_analysis);
            }
            if !is_skin_layer(layer) {
                return true;
            }
            let Ok(decoded) = decode_skin_layer(layer) else {
                return true;
            };
            let mask_needs_ai = layer["mask"]["ref"].as_str().is_some_and(|id| {
                masks
                    .as_ref()
                    .is_some_and(|list| list.iter().any(|m| m.id == id && uses_ai(m)))
            });
            let needs_analysis = match decoded {
                SkinLayer::SkinSmooth(None) => false,
                SkinLayer::SkinSmooth(Some(_)) => {
                    layer.get("ai").is_some() || layer.get("face_ref").is_some() || mask_needs_ai
                }
                SkinLayer::DnbManual(ref p) => {
                    p.skin_only
                        || layer.get("ai").is_some()
                        || layer.get("face_ref").is_some()
                        || mask_needs_ai
                }
            };
            needs_analysis && !has_analysis
        })
    }

    /// Installs the approved source-space R05 fields for this retouch snapshot.
    /// Face binding, slider limiting and brush editing happen before this render boundary.
    #[must_use]
    pub fn with_liquify_warp(mut self, params: &DevelopParams, warp: LiquifyWarp) -> Self {
        self.liquify = Some((params_hash(params, &["retouch"]), warp));
        self
    }

    fn liquify_warp(&self, params: &DevelopParams) -> Option<&LiquifyWarp> {
        let (key, warp) = self.liquify.as_ref()?;
        (*key == params_hash(params, &["retouch"])).then_some(warp)
    }

    /// Controls the SPEC-L03 `fx-light` rollout gate for glow/Orton and halation (default `false`
    /// until the aesthetic and Windows/GPU gates in T-L03-08/12 pass).
    #[must_use]
    pub const fn with_fx_light(mut self, enabled: bool) -> Self {
        self.fx_light = enabled;
        self
    }

    /// Whether the `fx-light` gate is enabled for glow/Orton and halation.
    #[must_use]
    pub const fn fx_light_enabled(&self) -> bool {
        self.fx_light
    }

    /// Number of N16 L3 global light-field preparations executed on cache misses.
    #[must_use]
    pub fn effects_light_prep_count(&self) -> u64 {
        self.effects_light_preps.load(Ordering::Relaxed)
    }

    /// Computes the source-pixel halo required by active pre-N17 nodes at L0 (for `ExportRender`).
    #[must_use]
    pub fn pre_n17_halo(&self, params: &DevelopParams) -> u32 {
        let liquify_halo = self.liquify_warp(params).map_or(0, |warp| warp.halo(0));
        let mut halo = self
            .presence
            .texture_halo(params)
            .saturating_add(liquify_halo);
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
        // Masks that cannot be resolved fail the render itself.
        halo.saturating_add(
            self.active_masks(params, 0, Quality::Export)
                .ok()
                .flatten()
                .map_or(0, |(_, plan)| plan.halo_px()),
        )
    }

    /// The masks of `params` and their plan at `level`; `None` when none of them changes the image.
    fn active_masks(
        &self,
        params: &DevelopParams,
        level: u8,
        quality: Quality,
    ) -> Result<Option<(Vec<Mask>, LocalPlan)>, ExecError> {
        if params.masks.is_empty() {
            return Ok(None);
        }
        let masks = decode_masks(params)?;
        let long_edge = self.config.long_edge_l0;
        let plan =
            LocalPlan::new(&masks, long_edge, long_edge, level, quality).map_err(exec_error)?;
        let active = plan.active().next().is_some();
        Ok(active.then_some((masks, plan)))
    }

    /// Whether N04N or a local adjustment of `params` reads the noise model of the image.
    #[must_use]
    pub fn needs_noise_model(params: &DevelopParams) -> bool {
        params.denoise.luma > 0
            || params.denoise.chroma > 0
            || decode_masks(params)
                .is_ok_and(|masks| masks.iter().any(|m| m.enabled && m.adjust.noise > 0))
    }

    /// Whether `params` asks for AI denoise. No backend exists yet, so N04N runs classic and the
    /// caller reports `ai_unavailable` (REQ-P09-12).
    #[must_use]
    pub fn ai_denoise_unavailable(params: &DevelopParams) -> bool {
        params.denoise.mode == DenoiseMode::Ai
    }

    /// Whether a mask of `params` that changes the image takes its plane from an AI analysis, or
    /// the masks cannot be read.
    #[must_use]
    pub fn needs_ai_masks(params: &DevelopParams) -> bool {
        decode_masks(params).map_or(true, |masks| {
            masks.iter().any(|m| {
                m.enabled && m.opacity > 0 && m.adjust != LocalAdjust::default() && uses_ai(m)
            })
        })
    }

    /// Whether an active classic Remove op meets a build without that engine
    /// (`engine_unavailable`, CHG-0076). Rendering such params fails.
    #[must_use]
    pub fn heal_engine_unavailable(params: &DevelopParams) -> bool {
        remove_unavailable(params)
    }

    /// Resolves `req` into GPU uniforms for [`literaw_gpu::develop::DevelopGpu`] (T-P11-21).
    /// This entry point accepts the pyramid level directly; an active N04N with a model requires
    /// [Self::gpu_camera_input] and [Self::gpu_frame_after_n04n] instead.
    ///
    /// # Errors
    /// Returns [`ExecError`] if camera colour matrices fail to resolve.
    pub fn gpu_frame(&self, req: &PreviewRequest<'_>) -> Result<Option<DevelopFrame>, ExecError> {
        if self.denoise.is_some() && (req.params.denoise.luma > 0 || req.params.denoise.chroma > 0)
        {
            return Ok(None);
        }
        self.gpu_frame_after_n04n(req)
    }

    /// Resolves GPU uniforms for camera RGB prepared with [Self::gpu_camera_input].
    ///
    /// Returns `Ok(None)` whenever an active node lacks a WGSL path in the preview chain or must
    /// fall back to the CPU executor (for example `WorkingRgb` sources, dehaze, LUTs,
    /// ICC output targets, local masks, retouch layers, light effects without a pyramid, heal ops,
    /// or unresolved profiles/Auto WB).
    ///
    /// # Errors
    /// Returns [`ExecError`] if camera colour matrices fail to resolve.
    pub fn gpu_frame_after_n04n(
        &self,
        req: &PreviewRequest<'_>,
    ) -> Result<Option<DevelopFrame>, ExecError> {
        self.gpu_frame_after_n04n_at_l0(req, self.inferred_l0(req.map.src_size, req.level))
    }

    /// Resolves the N05…N13 GPU stages shared by preview and tiled export.
    fn gpu_working(
        &self,
        p: &DevelopParams,
        level: u8,
        quality: Quality,
    ) -> Result<Option<DevelopWorking>, ExecError> {
        let Some((color_src, _)) = self.color_for(p) else {
            return Ok(None);
        };
        let wants_lut =
            (p.look.film_sim.is_some() || p.look.lut_id.is_some()) && p.look.amount != 0;
        let profile = match self.lookup_profile(p)? {
            ProfileLookup::Resolved(profile) => profile,
            ProfileLookup::Missing => return Ok(None),
        };
        let wants_denoise = p.denoise.luma > 0 || p.denoise.chroma > 0;
        if wants_denoise && self.denoise.is_none() {
            self.warn_once(
                WARN_N04N_NO_MODEL,
                "N04N",
                "denoise skipped because NoiseModel was not supplied",
            );
        }
        if !p.heal.ops.is_empty()
            || (p.wb.mode == WbMode::Auto && self.auto_color.is_none())
            || p.presence.dehaze != 0
            || wants_lut
            || !matches!(self.active_masks(p, level, quality), Ok(None))
            || !p.retouch.layers.is_empty()
        {
            return Ok(None);
        }

        let resolved = color_src
            .resolve_profile(p, profile.as_ref())
            .map_err(|e| ExecError::Other(e.to_string()))?;
        let tone = gpu_tone_stage(p);
        let curve_resolved = CurveResolved::from_params(&p.curve, &CURVE_CONSTS);
        let curve = (!curve_resolved.is_identity()).then(|| curve_resolved.bake());
        let presence = gpu_presence_stage(p, self.config.long_edge_l0, level);
        let sharpen = match gpu_sharpen_uniform(p, level) {
            GpuSharpen::None => None,
            GpuSharpen::Stage(u) => Some(u),
            GpuSharpen::FallbackCpu => return Ok(None),
        };
        let hsl = gpu_hsl_bytes(p);
        let grading = gpu_grading_bytes(p);
        let color_stack_skin = if p.look.skin_protect_scope == SkinProtectScope::ColorStack
            && p.look.skin_protect > 0
        {
            (f32::from(p.look.skin_protect) / 100.0).clamp(0.0, 1.0)
        } else {
            0.0
        };
        if color_stack_skin > 0.0 && self.look_skin_analysis().is_some() {
            return Ok(None);
        }

        Ok(Some(DevelopWorking {
            color: bytemuck::cast(resolved.params),
            dcp: resolved.tables,
            tone,
            curve,
            presence,
            sharpen,
            hsl,
            grading,
            color_stack_skin,
            effects: None,
        }))
    }

    /// Builds a GPU frame using the exact L0 source dimensions from the pyramid.
    ///
    /// # Errors
    /// Returns an error when resolving the frame parameters fails.
    pub fn gpu_frame_after_n04n_at_l0(
        &self,
        req: &PreviewRequest<'_>,
        l0: (u32, u32),
    ) -> Result<Option<DevelopFrame>, ExecError> {
        self.gpu_frame_inner(req, l0, None)
    }

    /// Builds a GPU frame backed by `pyramid`, supplying N15's full-frame L3 output to the GPU
    /// N16 light passes when `fx-light` and glow/halation are enabled.
    ///
    /// # Errors
    /// Returns [`ExecError`] if resolving frame parameters or N15 L3 fails.
    pub fn gpu_frame_with_pyramid(
        &self,
        pyramid: &PreviewPyramid,
        req: &PreviewRequest<'_>,
    ) -> Result<Option<DevelopFrame>, ExecError> {
        self.gpu_frame_inner(req, pyramid.dims(0), Some(pyramid))
    }

    fn gpu_frame_inner(
        &self,
        req: &PreviewRequest<'_>,
        l0: (u32, u32),
        pyramid: Option<&PreviewPyramid>,
    ) -> Result<Option<DevelopFrame>, ExecError> {
        let p = req.params;
        let light_wanted = has_light_effects(&p.effects);
        let light_pyramid = pyramid.filter(|_| self.fx_light && light_wanted);
        if light_wanted && light_pyramid.is_none() {
            return Ok(None);
        }
        let Some(working) = self.gpu_working(p, req.level, req.quality)? else {
            return Ok(None);
        };
        let transform = req.output.as_ref().unwrap_or(&self.default_srgb_u8);
        let out_gpu = transform.params([0; 2]);
        if out_gpu.out_bits != 8 || out_gpu.transfer == 4 || out_gpu.lut_size != 0 {
            return Ok(None);
        }
        let filter = match req.quality {
            Quality::Interactive => WarpFilter::Bilinear,
            Quality::Settled | Quality::Export => WarpFilter::Lanczos3,
        };
        let Some(warp_gpu) = warp_params_gpu(req.map, filter) else {
            return Ok(None);
        };

        let effects = if has_pixel_effects(&p.effects) || light_wanted {
            let view = self.effects_view(p, req.map, req.level, l0);
            let light = light_pyramid
                .map(|pyramid| self.prepare_gpu_light(pyramid, req, view.view_size))
                .transpose()?;
            let Some(stage) =
                view.gpu_stage(&p.effects, &req.ctx.source_fast_hash, req.level, light)
            else {
                return Ok(None);
            };
            Some(stage)
        } else {
            None
        };
        Ok(Some(DevelopFrame {
            color: working.color,
            dcp: working.dcp,
            tone: working.tone,
            curve: working.curve,
            presence: working.presence,
            sharpen: working.sharpen,
            hsl: working.hsl,
            grading: working.grading,
            color_stack_skin: working.color_stack_skin,
            effects,
            warp: bytemuck::cast(warp_gpu),
            out_size: [req.map.out_size.0, req.map.out_size.1],
            output: bytemuck::cast(out_gpu),
        }))
    }

    fn prepare_gpu_light(
        &self,
        pyramid: &PreviewPyramid,
        req: &PreviewRequest<'_>,
        view_size: (u32, u32),
    ) -> Result<EffectsLightStage, ExecError> {
        let l3 = pyramid
            .level(EFFECTS_GLOBAL_LEVEL)
            .ok_or_else(|| ExecError::Other("N16 needs a full L3 image".into()))?;
        let heal = HealRender::Preview {
            l0: pyramid.dims(0),
            exif: source_orientation(req.params, req.map.orient),
            pyramid_gen: req.pyramid_gen,
        };
        // The GPU preview is eligible only after rejecting active LUTs, masks and retouch layers.
        let (n15_key, entry) = self.run_n15_l3(
            l3,
            b"linear",
            req.pyramid_gen,
            req.params,
            req.ctx,
            req.session,
            None,
            None,
            Some(pyramid),
            heal,
            req.cancel,
        )?;
        let linear = rgb_entry_to_linear(&entry, l3.w, l3.h)?;
        let source = EffectsL3Source {
            width: linear.w,
            height: linear.h,
            rgba: Arc::from(linear.data),
        };
        let mut h = blake3::Hasher::new();
        h.update(&n15_key.0);
        h.update(&light_params_digest(&req.params.effects));
        h.update(&light_extra_key(view_size));
        let desc = self
            .registry
            .get(NodeId("N16"))
            .ok_or_else(|| ExecError::Other("unregistered node N16".into()))?;
        h.update(&desc.impl_version.to_le_bytes());
        Ok(gpu_light_stage(
            &req.params.effects,
            view_size,
            *h.finalize().as_bytes(),
            source,
        ))
    }

    /// Runs the shared CPU N04N before the GPU colour pass and returns the cache key and RGBA.
    /// `None` means the GPU can use the original N04 level directly.
    ///
    /// # Errors
    /// Returns [`ExecError`] if N04N fails or the request was cancelled.
    pub fn gpu_camera_input(
        &self,
        src: &LinearImage,
        req: &PreviewRequest<'_>,
    ) -> Result<Option<KeyedRgba>, ExecError> {
        if self.denoise.is_none()
            || (req.params.denoise.luma == 0 && req.params.denoise.chroma == 0)
        {
            return Ok(None);
        }
        let (key, entry) =
            self.run_until_node(&preview_args(src, req, HealRender::Skip), NodeId("N04R"))?;
        let CachePayload::Cpu(data) = &entry.payload else {
            return Err(ExecError::Other("N04N did not return f32 RGBA".into()));
        };
        Ok(Some((key, Arc::clone(data))))
    }

    /// Renders `req.level` of the post-N04 `pyramid` to RGBA8 sRGB.
    /// The RAW seed includes any N02 correction, and `pyramid_gen` identifies its pixels.
    ///
    /// # Errors
    /// Returns [`ExecError`] on missing pyramid level, dimension mismatch, cancellation, or node error.
    pub fn render_preview(
        &self,
        pyramid: &PreviewPyramid,
        req: &PreviewRequest<'_>,
    ) -> Result<PreviewFrame, ExecError> {
        self.render_preview_with_look(pyramid, req, self.resolve_look(&req.params.look))
    }

    /// Renders with the look resolved from `req.params.look` for the app's missing-LUT events.
    ///
    /// # Errors
    /// Returns the same errors as [Self::render_preview].
    pub fn render_preview_with_look(
        &self,
        pyramid: &PreviewPyramid,
        req: &PreviewRequest<'_>,
        look: LookResolved,
    ) -> Result<PreviewFrame, ExecError> {
        let level_img = pyramid
            .level(req.level)
            .ok_or_else(|| ExecError::Other(format!("pyramid level {} not resident", req.level)))?;
        self.render_linear_with_l0(level_img, req, pyramid.dims(0), Some(pyramid), look)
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
        let l0 = self.inferred_l0((src.w, src.h), req.level);
        self.render_linear_with_l0(src, req, l0, None, self.resolve_look(&req.params.look))
    }

    fn inferred_l0(&self, (width, height): (u32, u32), level: u8) -> (u32, u32) {
        if level == 0 {
            return (width, height);
        }
        let scale = 1 << level.min(4);
        let long = self.config.long_edge_l0;
        (
            width.saturating_mul(scale).min(long),
            height.saturating_mul(scale).min(long),
        )
    }

    fn effects_view(
        &self,
        params: &DevelopParams,
        map: &GeomMap,
        level: u8,
        l0: (u32, u32),
    ) -> EffectsView {
        let mut view = geom_at_l0(map, l0);
        let resized = (map.out_scale - 1.0).abs() > f64::EPSILON;
        if level != 0 || resized {
            let oriented = if view.orient.swaps_axes() {
                (l0.1, l0.0)
            } else {
                l0
            };
            let aspect = serde_json::to_value(params.geometry.crop.aspect).unwrap_or_default();
            view.out_size = crate::geom::crop::output_size(
                &view.crop,
                aspect.as_str().unwrap_or("free"),
                oriented,
            );
        }
        view.out_scale = 1.0;
        let resize_scale = if resized {
            (f64::from(map.out_size.0) / f64::from(view.out_size.0))
                .min(f64::from(map.out_size.1) / f64::from(view.out_size.1))
        } else {
            1.0
        };
        self.effects_views.resolve(&view, resize_scale)
    }

    #[allow(clippy::too_many_lines)] // Resolve shared input before running the preview phases.
    fn render_linear_with_l0(
        &self,
        src: &LinearImage,
        req: &PreviewRequest<'_>,
        l0: (u32, u32),
        pyramid: Option<&PreviewPyramid>,
        look: LookResolved,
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

        let heal = HealRender::Preview {
            l0,
            exif: source_orientation(req.params, req.map.orient),
            pyramid_gen: req.pyramid_gen,
        };
        let mut args = preview_args(src, req, heal);
        let look = self.prepare_look(&req.params.look, look);
        args.look = look.as_ref();
        let presence = self.preview_presence_prep(src, req, l0, pyramid, heal)?;
        args.presence_prep = presence.as_ref().map(|(prep, key)| (prep, key));
        let local = self.prepare_local(
            &args,
            || Ok(geom_at_l0(req.map, l0)),
            || SourceLevels::new(BaseImage::Borrowed(src), req.level, pyramid),
            heal,
        )?;
        args.local = local.as_ref();
        let light_active = self.fx_light && has_light_effects(&req.params.effects);
        let effects = (has_pixel_effects(&req.params.effects) || light_active)
            .then(|| self.effects_view(req.params, req.map, req.level, l0));
        let effects_light = if let Some(view) = effects.as_ref().filter(|_| light_active) {
            let l3_img = l3_source_image(src, req.level, pyramid)?;
            let map_l0 = (!req.params.masks.is_empty()).then(|| geom_at_l0(req.map, l0));
            self.prepare_effects_light(
                l3_img.as_ref(),
                b"linear",
                req.pyramid_gen,
                req.params,
                req.ctx,
                req.session,
                args.roi,
                req.level,
                req.quality,
                view.view_size,
                look.as_ref(),
                map_l0.as_ref(),
                pyramid,
                heal,
                req.cancel,
            )?
        } else {
            None
        };
        args.effects = effects.as_ref();
        args.effects_light = effects_light.as_deref();
        if Self::needs_skin_context(req.params) {
            return self.with_preview_skin_context(src, req, l0, pyramid, &args, |skin_ctx| {
                let mut run_args = args.clone();
                run_args.skin = Some(skin_ctx);
                let (pre_key, pre_entry) = self.run_pre_n17(&run_args)?;
                self.finish_preview(req, transform, pre_key, &pre_entry, run_args.roi)
            });
        }
        let (pre_key, pre_entry) = self.run_pre_n17(&args)?;
        self.finish_preview(req, transform, pre_key, &pre_entry, args.roi)
    }

    fn with_preview_skin_context<T>(
        &self,
        src: &LinearImage,
        req: &PreviewRequest<'_>,
        l0: (u32, u32),
        pyramid: Option<&PreviewPyramid>,
        args: &PreN17Args<'_>,
        observe: impl FnOnce(&SkinContext<'_>) -> Result<T, ExecError>,
    ) -> Result<T, ExecError> {
        let heal = args.heal;
        let map_l0 = geom_at_l0(req.map, l0);
        let skin_guide_owned = if args.local.is_some() {
            None
        } else {
            Some(self.build_neutral_guide(
                args,
                &map_l0,
                SourceLevels::new(BaseImage::Borrowed(src), req.level, pyramid),
            )?)
        };
        let (guide, guide_ctx) = if let Some(l) = args.local {
            (&l.guide, l.guide_ctx)
        } else if let Some((ref g, ctx)) = skin_guide_owned {
            (g, ctx)
        } else {
            return Err(ExecError::Other("missing skin guide".into()));
        };
        let read_rgb = |region: RenderRegion| -> Result<Vec<[f32; 3]>, SkinError> {
            let (img, img_level) = (region.level..=4)
                .find_map(|l| Some((guide.levels.get(l)?, l)))
                .ok_or(SkinError::Region)?;
            let mut level_args = coarse_args(args, img, img_level, heal);
            level_args.presence_prep = args.presence_prep;
            level_args.look = args.look;
            level_args.local = args.local;
            let (_, entry) = self
                .run_until_node(&level_args, NodeId("N15"))
                .map_err(exec_to_skin)?;
            let CachePayload::Cpu(level_rgb) = &entry.payload else {
                return Err(SkinError::Source("N15 skin input needs f32 RGB".into()));
            };
            if img_level == region.level {
                slice_rgb_region(
                    level_rgb,
                    Roi {
                        x: 0,
                        y: 0,
                        w: img.w,
                        h: img.h,
                    },
                    region,
                )
            } else {
                upsample_rgb_region(level_rgb, (img.w, img.h), img_level, region)
            }
        };
        let skin_ctx = SkinContext {
            l0_size: [l0.0, l0.1],
            seed_revision: req.pyramid_gen,
            map_l0,
            guide,
            guide_ctx,
            read_rgb: &read_rgb,
        };
        observe(&skin_ctx)
    }

    /// Renders the pre-N15 linear Rec.2020 RGB at `level` (or the coarsest available level if
    /// `level` is finer than what the pyramid holds), in source coordinates S.
    ///
    /// # Errors
    /// A source level is unavailable, a node fails, or the render was cancelled.
    pub fn render_pre_n15(
        &self,
        l0: &LinearImage,
        pyramid: &PreviewPyramid,
        req: &PreviewRequest<'_>,
        level: u8,
    ) -> Result<(u32, u32, Arc<[f32]>), ExecError> {
        let size = pyramid.dims(0);
        let heal = HealRender::Preview {
            l0: size,
            exif: source_orientation(req.params, req.map.orient),
            pyramid_gen: req.pyramid_gen,
        };
        let mut args = preview_args(l0, req, heal);
        let look = self.prepare_look(&req.params.look, self.resolve_look(&req.params.look));
        args.look = look.as_ref();
        let presence = self.preview_presence_prep(l0, req, size, Some(pyramid), heal)?;
        args.presence_prep = presence.as_ref().map(|(prep, key)| (prep, key));
        let local = self.prepare_local(
            &args,
            || Ok(geom_at_l0(req.map, size)),
            || SourceLevels::new(BaseImage::Borrowed(l0), 0, Some(pyramid)),
            heal,
        )?;
        args.local = local.as_ref();
        let (w, h, entry) = if level == 0 {
            let (_, entry) = self.run_until_node(&args, NodeId("N15"))?;
            (l0.w, l0.h, entry)
        } else {
            let (img, img_level) = (level..=4)
                .find_map(|l| Some((pyramid.level(l)?, l)))
                .unwrap_or((l0, 0));
            let mut level_args = coarse_args(&args, img, img_level, heal);
            level_args.presence_prep = args.presence_prep;
            level_args.look = args.look;
            level_args.local = args.local;
            let (_, entry) = self.run_until_node(&level_args, NodeId("N15"))?;
            (img.w, img.h, entry)
        };
        let CachePayload::Cpu(rgb) = &entry.payload else {
            return Err(ExecError::Other("N15 blemish input needs f32 RGB".into()));
        };
        Ok((w, h, Arc::clone(rgb)))
    }

    /// Measures the R01–R03 skin stack and returns the actual pre/post R04 crops at the retouch observation scale.
    /// Runs the same pre-N15 passes, skin preparation and feature operators as preview.
    ///
    /// # Errors
    /// A source level is unavailable, a node fails, or the observation was cancelled.
    pub fn observe_retouch(
        &self,
        l0: &LinearImage,
        pyramid: &PreviewPyramid,
        req: &PreviewRequest<'_>,
        face_width: f32,
    ) -> Result<RetouchObservation, ExecError> {
        let Some(faces) = &self.faces else {
            return Ok(RetouchObservation::default());
        };
        let Some(analysis) = &self.feature_analysis else {
            return Ok(RetouchObservation::default());
        };
        let size = pyramid.dims(0);
        let heal = HealRender::Preview {
            l0: size,
            exif: source_orientation(req.params, req.map.orient),
            pyramid_gen: req.pyramid_gen,
        };
        let mut args = preview_args(l0, req, heal);
        let look = self.prepare_look(&req.params.look, self.resolve_look(&req.params.look));
        args.look = look.as_ref();
        let presence = self.preview_presence_prep(l0, req, size, Some(pyramid), heal)?;
        args.presence_prep = presence.as_ref().map(|(prep, key)| (prep, key));
        let local = self.prepare_local(
            &args,
            || Ok(geom_at_l0(req.map, size)),
            || SourceLevels::new(BaseImage::Borrowed(l0), 0, Some(pyramid)),
            heal,
        )?;
        args.local = local.as_ref();
        let work = OklabWork::new().map_err(|error| ExecError::Other(error.to_string()))?;
        self.with_preview_skin_context(l0, req, size, Some(pyramid), &args, |ctx| {
            self.with_prepared_skin(&args, ctx, ctx.read_rgb, |skin, stack| {
                let mut observed = RetouchObservation::default();
                for face in &faces.faces {
                    let roi = tone_canonical_roi(
                        face,
                        Some(analysis),
                        analysis.coords.as_ref(),
                        ctx.l0_size,
                    );
                    if let Some(mut metrics) =
                        stack.measure_face(face, roi).map_err(skin_to_exec)?
                    {
                        skin.fill_smoothing(face.face_id, &mut metrics);
                        observed.skin.push(metrics);
                    }
                    let Some(feature) = analysis.faces.iter().find(|f| f.id == face.face_id) else {
                        continue;
                    };
                    if let Some(crop) = self.observe_features(
                        &args,
                        stack,
                        feature,
                        face.face_w_px,
                        face_width,
                        &work,
                    )? {
                        observed.features.insert(face.face_id, crop);
                    }
                }
                Ok(observed)
            })
        })
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
    fn observe_features(
        &self,
        args: &PreN17Args<'_>,
        stack: &PreparedTone<'_>,
        face: &FeatureFace,
        native_width: f32,
        face_width: f32,
        work: &OklabWork,
    ) -> Result<Option<ObservationCrop>, ExecError> {
        let Some(analysis) = &self.feature_analysis else {
            return Ok(None);
        };
        if !native_width.is_finite() || native_width <= 0.0 {
            return Ok(None);
        }
        let level = measurement_level(native_width).min(4) as u8;
        let step = 1 << level;
        let full = (
            analysis.source_size_l0[0].div_ceil(step),
            analysis.source_size_l0[1].div_ceil(step),
        );
        let Some(roi) = feature_roi(face, level, full) else {
            return Ok(None);
        };
        let read = |roi| {
            stack
                .render(region_of(roi, level))
                .map(Vec::into_flattened)
                .map_err(skin_to_exec)
        };
        let crop =
            self.prepare_feature_crop(analysis, face, roi, level, read(roi)?, work, args.cancel)?;
        let mut rgb = crop.rgb.clone();
        let mut patches = Vec::new();
        let mut caps = Vec::new();
        for (_, target, layer, opacity) in feature_edits(analysis, args.params) {
            if target.id == face.id {
                let (patch, hits) = crop.apply(layer, opacity, work, &patches)?;
                caps.extend(crop.cap_activity(layer, hits));
                patches.extend(patch);
            }
        }
        apply_feature_patches(&mut rgb, roi, &patches);
        Ok(Some(crop.observation(
            work,
            &rgb,
            caps,
            face_width * step as f32 / native_width,
        )))
    }

    #[allow(clippy::too_many_arguments)]
    fn run_n15_l3(
        &self,
        l3_src: &LinearImage,
        seed_tag: &[u8],
        pyramid_gen: u64,
        params: &DevelopParams,
        ctx: &RenderCtx,
        session: &str,
        look: Option<&PreparedLook>,
        local_map: Option<&GeomMap>,
        pyramid: Option<&PreviewPyramid>,
        heal: HealRender<'_>,
        cancel: &CancellationToken,
    ) -> Result<(CacheKey, Arc<CacheEntry>), ExecError> {
        let mut ctx_l3 = ctx.clone();
        ctx_l3.display_profile = None;
        let roi = Roi {
            x: 0,
            y: 0,
            w: l3_src.w,
            h: l3_src.h,
        };
        let seed_rgba: Arc<[f32]> = Arc::from(flatten_rgba(&l3_src.data));
        let seed_key = seed_cache_key(
            &ctx_l3,
            EFFECTS_GLOBAL_LEVEL,
            roi,
            pyramid_gen,
            seed_tag,
            seed_rgba.len(),
        );
        let mut l3_args = PreN17Args {
            params,
            ctx: &ctx_l3,
            session,
            roi,
            full_size: (l3_src.w, l3_src.h),
            level: EFFECTS_GLOBAL_LEVEL,
            quality: Quality::Settled,
            cancel,
            seed_key,
            seed_rgba,
            skip_n04n: false,
            tone_grid: None,
            presence_prep: None,
            look,
            local: None,
            effects: None,
            effects_light: None,
            feature_patches: None,
            skin: None,
            heal,
        };
        let local = if let Some(map_l0) = local_map {
            self.prepare_local(
                &l3_args,
                || Ok(geom_at_l0(map_l0, map_l0.src_size)),
                || SourceLevels::new(BaseImage::Borrowed(l3_src), EFFECTS_GLOBAL_LEVEL, pyramid),
                heal,
            )?
        } else {
            None
        };
        l3_args.local = local.as_ref();
        self.run_until_node(&l3_args, NodeId("N16"))
    }

    #[allow(clippy::too_many_arguments)]
    fn prepare_effects_light(
        &self,
        l3_src: &LinearImage,
        seed_tag: &[u8],
        pyramid_gen: u64,
        params: &DevelopParams,
        ctx: &RenderCtx,
        session: &str,
        roi: Roi,
        level: u8,
        quality: Quality,
        view_size: (u32, u32),
        look: Option<&PreparedLook>,
        local_map: Option<&GeomMap>,
        pyramid: Option<&PreviewPyramid>,
        heal: HealRender<'_>,
        cancel: &CancellationToken,
    ) -> Result<Option<Arc<GlobalData<LinearImage>>>, ExecError> {
        if !self.fx_light || !has_light_effects(&params.effects) {
            return Ok(None);
        }
        let (n15_l3_key, n15_l3_entry) = self.run_n15_l3(
            l3_src,
            seed_tag,
            pyramid_gen,
            params,
            ctx,
            session,
            look,
            local_map,
            pyramid,
            heal,
            cancel,
        )?;
        let exec_req = ExecRequest {
            params,
            ctx,
            session,
            roi,
            level,
            quality,
            cancel,
        };
        let mut passes = self
            .effects_global
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        prepare_n16_light_lazy(
            &mut passes,
            &exec_req,
            n15_l3_key,
            (l3_src.w, l3_src.h),
            view_size,
            || {
                self.effects_light_preps.fetch_add(1, Ordering::Relaxed);
                rgb_entry_to_linear(&n15_l3_entry, l3_src.w, l3_src.h)
            },
        )
    }

    fn preview_presence_prep(
        &self,
        src: &LinearImage,
        req: &PreviewRequest<'_>,
        l0: (u32, u32),
        pyramid: Option<&PreviewPyramid>,
        heal: HealRender<'_>,
    ) -> Result<Option<(PresencePrepared, CacheKey)>, ExecError> {
        #[cfg(feature = "patent-review-filters")]
        {
            let _ = (src, req, l0, pyramid, heal);
            Ok(None)
        }
        #[cfg(not(feature = "patent-review-filters"))]
        {
            if req.params.presence.dehaze == 0 || !req.params.heal.ops.is_empty() {
                return Ok(None);
            }
            let preferred = analysis_level(l0.0 as usize, l0.1 as usize, 0);
            let owned;
            let (analysis, level) = if let Some(image) = pyramid.and_then(|p| p.level(preferred)) {
                (image, preferred)
            } else {
                let level = preferred.max(req.level);
                owned = downsample_presence(src, req.level, level);
                (owned.as_ref(), level)
            };
            let analysis_req = PreviewRequest {
                level,
                output: None,
                ..*req
            };
            let (haze, key) = self
                .prepare_presence_haze(&preview_args(analysis, &analysis_req, heal), req.level)?;
            Ok(Some((PresencePrepared::with_haze(haze), key)))
        }
    }

    #[cfg(not(feature = "patent-review-filters"))]
    fn prepare_presence_haze(
        &self,
        args: &PreN17Args<'_>,
        render_level: u8,
    ) -> Result<(Arc<DehazePrepared>, CacheKey), ExecError> {
        let (key, entry) = self.run_until_node(args, NodeId("N10"))?;
        let CachePayload::Cpu(rgb) = &entry.payload else {
            return Err(ExecError::Other("N10 analysis needs f32 RGB".into()));
        };
        let haze = self
            .presence
            .prepare_analysis_haze(rgb, args.roi, args.level, render_level);
        if args.cancel.is_cancelled() {
            return Err(ExecError::Cancelled);
        }
        Ok((haze, key))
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
    /// this exact executor and node order. Supply a post-N04 linear seed for an active N02.
    /// `has_lens_vignette` flags a correction that a low-level raw caller has not prepared.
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
        if has_lens_vignette && matches!(&source, ExportSource::Raw(_)) {
            self.warn_once(
                WARN_N02_VIGNETTE,
                "N02",
                "raw tile source needs a prepared N02 seed",
            );
        }
        let look = self.prepare_look(&params.look, self.resolve_look(&params.look));
        DevelopTileSource {
            executor: Arc::clone(self),
            source,
            params,
            ctx,
            session: session.into(),
            level,
            cancel,
            demosaic: None,
            n04n_applied: false,
            tone_grid: None,
            presence_prep: None,
            look,
            feature_patches: None,
            heal_plan: None,
            geometry: None,
            effects_view: None,
            effects_light: None,
            local_prep: None,
            skin_guide: None,
            gpu: None,
            gpu_working: None,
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
        self.run_between(args, None, stop_before)
    }

    /// Runs pixel nodes in registry topological order after `start_after` (or from N04 when `None`)
    /// and strictly before `stop_before`, releasing intermediate buffers once no later node needs
    /// them.
    #[allow(clippy::too_many_lines)]
    fn run_between(
        &self,
        args: &PreN17Args<'_>,
        start_after: Option<(NodeId, CacheKey, Arc<CacheEntry>)>,
        stop_before: NodeId,
    ) -> Result<(CacheKey, Arc<CacheEntry>), ExecError> {
        let p = args.params;
        let is_sub_roi = args.roi.x != 0
            || args.roi.y != 0
            || args.roi.w != args.full_size.0
            || args.roi.h != args.full_size.1;

        let mut done: HashMap<NodeId, (CacheKey, Arc<CacheEntry>)> = HashMap::new();
        let (mut last, start_id) = if let Some((id, key, entry)) = start_after {
            done.insert(id, (key, Arc::clone(&entry)));
            ((key, entry), Some(id))
        } else {
            let seed_bytes = size_of_val(&*args.seed_rgba) as u64;
            let seed_entry = Arc::new(CacheEntry::new(
                CachePayload::Cpu(Arc::clone(&args.seed_rgba)),
                seed_bytes,
                NodeId("N04"),
                args.level,
                args.session.to_owned(),
            ));
            done.insert(NodeId("N04"), (args.seed_key, Arc::clone(&seed_entry)));
            ((args.seed_key, seed_entry), None)
        };

        let topo = self.graph.topo();
        let stop_idx = topo
            .iter()
            .position(|&id| id == stop_before)
            .unwrap_or(topo.len());
        let active = &topo[..stop_idx];
        let start_idx = start_id
            .and_then(|id| active.iter().position(|&n| n == id).map(|i| i + 1))
            .unwrap_or(0);
        let need_n10d_for_n13 = active[start_idx..].contains(&NodeId("N13"))
            && args.look.is_some_and(|l| {
                l.resolved.skin_scope == SkinProtectScope::ColorStack
                    && l.resolved.skin_protect > 0.0
            });

        let profile = if matches!(self.config.color, SourceColor::Raw(_))
            && active[start_idx..]
                .iter()
                .any(|id| matches!(id.0, "N05" | "N06" | "N07"))
        {
            match self.lookup_profile(p)? {
                ProfileLookup::Resolved(profile) => profile,
                ProfileLookup::Missing => {
                    self.warn_once(
                        WARN_N06_PROFILE,
                        "N06",
                        "camera profile was not found in local store; using camera matrix",
                    );
                    None
                }
            }
        } else {
            None
        };

        for (offset, &id) in active[start_idx..].iter().enumerate() {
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
                "N04R" => self.step_n04r(desc, args, prev)?,
                "N05" => self.step_n05(desc, p, args, &in_keys, &in_entries, profile.as_ref())?,
                "N06" => {
                    self.step_n06(desc, p, args, &in_keys, &in_entries, prev, profile.as_ref())?
                }
                "N07" => {
                    self.step_n07(desc, p, args, &in_keys, &in_entries, prev, profile.as_ref())?
                }
                "N08" => self.step_n08(desc, p, args, &in_keys, &in_entries, prev)?,
                "N09" => self.step_n09(desc, p, args, &in_keys, &in_entries, prev)?,
                "N10" => self.step_n10(desc, p, args, is_sub_roi, &in_keys, &in_entries, prev)?,
                "N10D" => self.step_n10d(desc, p, args, &in_keys, &in_entries, prev)?,
                "N11" => self.step_n11(desc, p, args, &in_keys, &in_entries, prev)?,
                "N12" => self.step_n12(desc, p, args, &in_keys, &in_entries, prev)?,
                "N13" => self.step_n13(desc, p, args, &done, &in_keys, &in_entries, prev)?,
                "N14" => self.step_n14(desc, args, &in_entries, prev)?,
                "N15" => self.step_n15(desc, args, prev)?,
                "N16" => self.step_n16(desc, args, prev)?,
                other => {
                    return Err(ExecError::Other(format!(
                        "unexpected pre-N17 node {other} in registry"
                    )));
                }
            };

            last = (next.0, Arc::clone(&next.1));
            done.insert(id, next);
            let remaining = &active[start_idx + offset + 1..];
            done.retain(|&node_id, _| {
                if node_id == NodeId("N10D")
                    && need_n10d_for_n13
                    && remaining.contains(&NodeId("N13"))
                {
                    return true;
                }
                remaining.iter().any(|&later| {
                    self.registry
                        .get(later)
                        .is_some_and(|d| d.inputs.contains(&node_id))
                })
            });
        }
        Ok(last)
    }

    fn step_n16(
        &self,
        desc: &NodeDesc,
        args: &PreN17Args<'_>,
        prev: (CacheKey, Arc<CacheEntry>),
    ) -> Result<(CacheKey, Arc<CacheEntry>), ExecError> {
        let effects = &args.params.effects;
        let light_wanted = has_light_effects(effects);
        if light_wanted && !self.fx_light {
            self.warn_once(
                WARN_N16_EFFECTS,
                "N16",
                "glow and halation disabled by fx-light gate",
            );
        }
        let light_active = self.fx_light && light_wanted;
        let pixel_active = has_pixel_effects(effects);
        if !pixel_active && !light_active {
            return Ok(prev);
        }
        let view = args
            .effects
            .ok_or_else(|| ExecError::Other("N16 needs the render geometry".into()))?;
        let CachePayload::Cpu(input) = &prev.1.payload else {
            return Err(ExecError::Other("N16 needs f32 RGB input".into()));
        };
        let active_effects = if light_active {
            effects.clone()
        } else {
            Effects {
                grain: effects.grain.clone(),
                vignette: effects.vignette.clone(),
                ..Effects::default()
            }
        };
        let frame = cpu_ref::EffectsFrame {
            roi: args.roi,
            level: args.level,
            source_size: view.source_size,
            view_size: view.view_size,
            resize_scale: view.resize_scale,
            source_fast_hash: &args.ctx.source_fast_hash,
            source_to_view: &|s| view.coords.source_to_view(s),
        };
        let light = light_active.then_some(args.effects_light).flatten();
        let output = cpu_ref::apply(input, &active_effects, &frame, light)?;
        if output.non_finite != 0 {
            tracing::debug!(
                node = "N16",
                non_finite = output.non_finite,
                "sanitized effects pixels"
            );
        }
        if output.orton_clamped != 0 {
            tracing::debug!(
                node = "N16",
                orton_clamped = output.orton_clamped,
                "clamped Orton decode pixels"
            );
        }
        // N16 has CacheClass::None. N17 still needs to distinguish its inputs.
        let mut key_ext = Vec::with_capacity(72);
        key_ext.extend_from_slice(&view.key);
        key_ext.extend_from_slice(&view.resize_scale.to_le_bytes());
        if let Some(light) = light {
            key_ext.extend_from_slice(&light.key.0);
        }
        let key = cache_key(
            desc,
            &params_hash(args.params, desc.sections),
            &[prev.0],
            &key_ext,
            args.roi,
            args.level,
            args.quality,
            args.ctx,
        );
        let bytes = size_of_val(&*output.pixels) as u64;
        Ok((
            key,
            Arc::new(CacheEntry::new(
                CachePayload::Cpu(output.pixels),
                bytes,
                desc.id,
                args.level,
                args.session.to_owned(),
            )),
        ))
    }

    fn step_n14(
        &self,
        desc: &NodeDesc,
        args: &PreN17Args<'_>,
        in_entries: &[Arc<CacheEntry>],
        prev: (CacheKey, Arc<CacheEntry>),
    ) -> Result<(CacheKey, Arc<CacheEntry>), ExecError> {
        let Some(local) = args.local else {
            return Ok(prev);
        };
        let key = cache_key(
            desc,
            &params_hash(args.params, desc.sections),
            &[prev.0],
            &local.key_ext,
            args.roi,
            args.level,
            args.quality,
            args.ctx,
        );
        let entry =
            self.run_cached_node(desc, key, args.level, args.session, args.cancel, || {
                LocalNode {
                    long_edge_l0: self.config.long_edge_l0,
                    o_long_l0: self.config.long_edge_l0,
                    prepare: |masks: &[Mask], pixels: &[[f32; 3]], roi, level| {
                        self.local_inputs(local, args, masks, pixels, roi, level)
                    },
                }
                .run_cpu(args.params, node_input(in_entries, args))
            })?;
        Ok((key, entry))
    }

    fn mask_evaluator<'a>(
        &'a self,
        args: &PreN17Args<'a>,
        map: &'a GeomMap,
        guide: &'a NeutralGuide<'a>,
        guide_ctx: [u8; 32],
    ) -> Result<MaskEvaluator<'a>, ExecError> {
        Ok(MaskEvaluator {
            map,
            guide,
            ai: self.feature_analysis.as_ref(),
            scene_masks: &self.scene_masks,
            cache: MaskCache::new(self.cache.as_ref(), args.session, guide_ctx),
            last_strokes: &self.last_strokes,
            work: OklabWork::new().map_err(|e| ExecError::Other(e.to_string()))?,
            cancel: args.cancel,
        })
    }

    /// Alpha planes and haze veil of one ROI; `pixels` is the unmodified N13 output there.
    fn local_inputs(
        &self,
        prep: &LocalPrep<'_>,
        args: &PreN17Args<'_>,
        masks: &[Mask],
        pixels: &[[f32; 3]],
        roi: Roi,
        level: u8,
    ) -> Result<LocalInputs, ExecError> {
        let evaluator = self.mask_evaluator(args, &prep.map, &prep.guide, prep.guide_ctx)?;
        let (w, h) = (roi.w as usize, roi.h as usize);
        let mut alpha = Vec::with_capacity(masks.len());
        for (mask, source) in masks.iter().zip(&prep.alpha) {
            if args.cancel.is_cancelled() {
                return Err(ExecError::Cancelled);
            }
            alpha.push(match source {
                LocalAlpha::Unused => Vec::new(),
                LocalAlpha::Zero => vec![0.0; pixels.len()],
                LocalAlpha::Image(from, plane) => {
                    finish(
                        plane,
                        mask,
                        *from,
                        level,
                        [roi.x as usize, roi.y as usize, w, h],
                    )
                    .data
                }
                LocalAlpha::Tile => {
                    let filtered = evaluator.filtered(mask, region_of(roi, level), pixels)?;
                    let data = filtered.to_vec();
                    finish(&Plane { w, h, data }, mask, level, level, [0, 0, w, h]).data
                }
            });
        }
        let haze = prep.haze.as_ref().map(|(haze, shift)| {
            let veil = pixels
                .par_iter()
                .enumerate()
                .map(|(i, rgb)| {
                    let luma: f32 = (rgb.iter().zip(Y_REC2020))
                        .map(|(v, k)| if v.is_finite() { v.max(0.0) * k } else { 0.0 })
                        .sum();
                    haze.t_hat_grid.eval_base(
                        (roi.x as usize + i % w) >> shift,
                        (roi.y as usize + i / w) >> shift,
                        luma / haze.stats.norm_s,
                    )
                })
                .collect();
            (haze.stats, veil)
        });
        Ok(LocalInputs {
            alpha,
            haze,
            noise: prep.noise.clone(),
        })
    }

    /// Image-wide inputs of N14, shared by every tile: neutral guide, whole-image feather passes,
    /// airlight of N10 (DEC-045) and the noise model. `None` when no mask changes the image.
    #[allow(clippy::too_many_lines)]
    fn prepare_local<'s>(
        &self,
        args: &PreN17Args<'_>,
        map: impl FnOnce() -> Result<GeomMap, ExecError>,
        levels: impl FnOnce() -> SourceLevels<'s>,
        heal: HealRender<'_>,
    ) -> Result<Option<LocalPrep<'s>>, ExecError> {
        let Some((masks, plan)) = self.active_masks(args.params, args.level, args.quality)? else {
            return Ok(None);
        };
        let o_long = self.config.long_edge_l0;
        let map = map()?;
        let other = |e: literaw_color::ColorError| ExecError::Other(e.to_string());
        let color = match &self.config.color {
            SourceColor::Raw(src) => Some(src.resolve(&DevelopParams::default()).map_err(other)?),
            SourceColor::WorkingRgb => None,
        };
        let guide = NeutralGuide::new(levels(), color).map_err(other)?;
        // Colour data never changes within an executor; the seed key names the source pixels.
        let mut hash = blake3::Hasher::new();
        hash.update(b"n14-guide-v1");
        hash.update(&args.seed_key.0);
        hash_source_frame(&mut hash, &map);
        let guide_ctx = *hash.finalize().as_bytes();
        let mut key = blake3::Hasher::new();
        key.update(b"n14-local-v1");
        key.update(&guide_ctx);

        let evaluator = self.mask_evaluator(args, &map, &guide, guide_ctx)?;
        let mut alpha: Vec<_> = masks.iter().map(|_| LocalAlpha::Unused).collect();
        let mut inputs = HashMap::new();
        let (mut dehaze, mut noise) = (false, false);
        for index in plan.active() {
            let mask = &masks[index];
            dehaze |= mask.adjust.dehaze != 0;
            noise |= mask.adjust.noise != 0;
            if uses_ai(mask) {
                if let Some(analysis) = &self.feature_analysis {
                    key.update(&analysis.key);
                }
                let missing =
                    misses_ai_plane(mask, self.feature_analysis.as_ref(), &self.scene_masks);
                key.update(&[u8::from(missing)]);
                // Hash availability per component as masks can mix available and missing planes.
                for shape in
                    std::iter::once(&mask.base).chain(mask.components.iter().map(|c| &c.shape))
                {
                    if let crate::params::mask::Shape::Ai { ai, .. } = shape {
                        let present = ai
                            .maskset_hash
                            .as_ref()
                            .is_some_and(|id| self.scene_masks.contains_key(id));
                        key.update(&[u8::from(present)]);
                    }
                }
                if missing {
                    self.warn_once(WARN_N14_AI, "N14", "AI mask plane is unavailable");
                    if mask.invert {
                        // Inverting the empty plane would select the whole image.
                        alpha[index] = LocalAlpha::Zero;
                        continue;
                    }
                }
            }
            let level = FeatherPlan::for_render(mask.feather, o_long, args.level).level;
            if level <= args.level {
                alpha[index] = LocalAlpha::Tile;
                continue;
            }
            let (w, h) = (
                map.src_size.0.div_ceil(1 << level),
                map.src_size.1.div_ceil(1 << level),
            );
            let mut pixels: &[[f32; 3]] = &[];
            if reads_pixels(mask) {
                let entry = match inputs.entry(level) {
                    std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
                    std::collections::hash_map::Entry::Vacant(entry) => {
                        // The coarse image goes through the same nodes in preview and export.
                        let image = guide.levels.get(level).ok_or_else(|| {
                            ExecError::Other(format!("N14 source level {level} missing"))
                        })?;
                        let coarse = coarse_args(args, image, level, heal);
                        let (n13_key, n13) = self.run_until_node(&coarse, NodeId("N14"))?;
                        key.update(&n13_key.0);
                        entry.insert(n13)
                    }
                };
                let CachePayload::Cpu(rgb) = &entry.payload else {
                    return Err(ExecError::Other("N14 analysis needs f32 RGB".into()));
                };
                pixels = rgb.as_chunks::<3>().0;
            }
            let roi = Roi { x: 0, y: 0, w, h };
            let data = evaluator
                .filtered(mask, region_of(roi, level), pixels)?
                .to_vec();
            let (w, h) = (w as usize, h as usize);
            alpha[index] = LocalAlpha::Image(level, Plane { w, h, data });
        }

        let haze = if dehaze {
            let (haze, haze_key, shift) =
                self.local_haze(args, map.src_size, &guide.levels, heal)?;
            key.update(&haze_key.0);
            Some((haze, shift))
        } else {
            None
        };
        let noise = if noise {
            let model = self.working_noise(args.params)?;
            key.update(bytemuck::cast_slice(&[model.a, model.b]));
            Some(model)
        } else {
            None
        };
        Ok(Some(LocalPrep {
            map,
            guide,
            guide_ctx,
            alpha,
            haze,
            noise,
            key_ext: *key.finalize().as_bytes(),
        }))
    }

    /// Airlight and veil of the N10 input at 1/8 size, as N10 dehaze prepares them. The last value
    /// is the shift from render pixels to the pixels of the veil grid.
    fn local_haze(
        &self,
        args: &PreN17Args<'_>,
        l0: (u32, u32),
        levels: &SourceLevels<'_>,
        heal: HealRender<'_>,
    ) -> Result<(Arc<DehazePrepared>, CacheKey, u8), ExecError> {
        // The level N10 takes, so that every render level and export read the same airlight.
        let mut level = analysis_level(l0.0 as usize, l0.1 as usize, 0);
        if cfg!(feature = "patent-review-filters") || levels.get(level).is_none() {
            level = level.max(args.level);
        }
        let image = levels
            .get(level)
            .ok_or_else(|| ExecError::Other("N14 dehaze source missing".into()))?;
        let coarse = coarse_args(args, image, level, heal);
        #[cfg(not(feature = "patent-review-filters"))]
        {
            let (haze, key) = self.prepare_presence_haze(&coarse, args.level)?;
            Ok((haze, key, 0))
        }
        // shortcut: the guided grid of this review-only build cannot be rescaled, so tiles read it
        // with nearest sampling; rescale it if the feature ever ships.
        #[cfg(feature = "patent-review-filters")]
        {
            let (key, entry) = self.run_until_node(&coarse, NodeId("N10"))?;
            let CachePayload::Cpu(rgb) = &entry.payload else {
                return Err(ExecError::Other("N14 dehaze needs f32 RGB".into()));
            };
            let haze = crate::nodes::presence::dehaze::prepare_dehaze(
                rgb,
                image.w as usize,
                image.h as usize,
                f64::from(self.config.long_edge_l0) / f64::from(1u32 << level),
                level,
                &PRESENCE_CONSTS_V1,
            );
            Ok((Arc::new(haze), key, level - args.level))
        }
    }

    /// The camera noise model carried through white balance, camera matrix and exposure, exact for
    /// neutral colours. Without a model the noise adjustment has nothing to remove.
    ///
    /// shortcut: the slopes of tone, curve and look are ignored, so strongly lifted shadows keep
    /// some noise; scale by the local slope if that shows.
    #[allow(clippy::cast_possible_truncation)] // the model is f32
    fn working_noise(&self, params: &DevelopParams) -> Result<NoiseModel, ExecError> {
        let Some(camera) = &self.config.noise_model else {
            self.warn_once(
                WARN_N14_NOISE,
                "N14",
                "local noise reduction skipped because NoiseModel was not supplied",
            );
            return Ok(NoiseModel {
                a: [0.0; 3],
                b: [0.0; 3],
                wb: [1.0; 3],
                valid_bins: [0; 3],
                fallback: true,
                impl_version: String::new(),
            });
        };
        let other = |e: literaw_color::ColorError| ExecError::Other(e.to_string());
        let profile = match self.lookup_profile(params)? {
            ProfileLookup::Resolved(profile) => profile,
            ProfileLookup::Missing => None,
        };
        let base_ev = effective_base_ev(self.exposure.0, profile.as_ref());
        let gain = f64::from(ExposureResolved::from_params(&params.exposure, base_ev).gain);
        let mut to_work = [[0.0; 3]; 3];
        match self.color_for(params) {
            Some((src, _)) => {
                let color = src
                    .resolve_profile(params, profile.as_ref())
                    .map_err(other)?
                    .params;
                for (row, out) in to_work.iter_mut().enumerate() {
                    for (col, v) in out.iter_mut().enumerate() {
                        let m = f64::from(color.cam_to_work[col][row]);
                        *v = m * f64::from(color.wb_mul[col]) * gain;
                    }
                }
            }
            None => {
                for (i, row) in to_work.iter_mut().enumerate() {
                    row[i] = gain;
                }
            }
        }
        // Camera value of each channel per unit of neutral working RGB.
        let neutral = literaw_color::primaries::mat_inv(&to_work)
            .map_err(other)?
            .map(|row| row.iter().sum::<f64>().max(0.0));
        let carry = |per_channel: [f64; 3]| {
            to_work.map(|row| {
                let var: f64 = (row.iter().zip(per_channel)).map(|(m, v)| m * m * v).sum();
                var as f32
            })
        };
        Ok(NoiseModel {
            a: carry(std::array::from_fn(|c| f64::from(camera.a[c]) * neutral[c])),
            b: carry(camera.b.map(f64::from)),
            wb: [1.0; 3],
            ..camera.clone()
        })
    }

    fn build_neutral_guide<'s>(
        &self,
        args: &PreN17Args<'_>,
        map: &GeomMap,
        levels: SourceLevels<'s>,
    ) -> Result<(NeutralGuide<'s>, [u8; 32]), ExecError> {
        let other = |e: literaw_color::ColorError| ExecError::Other(e.to_string());
        let color = match &self.config.color {
            SourceColor::Raw(src) => Some(src.resolve(&DevelopParams::default()).map_err(other)?),
            SourceColor::WorkingRgb => None,
        };
        let guide = NeutralGuide::new(levels, color).map_err(other)?;
        let mut hash = blake3::Hasher::new();
        hash.update(b"n14-guide-v1");
        hash.update(&args.seed_key.0);
        hash_source_frame(&mut hash, map);
        Ok((guide, *hash.finalize().as_bytes()))
    }

    #[allow(clippy::too_many_lines)]
    fn step_n15(
        &self,
        desc: &NodeDesc,
        args: &PreN17Args<'_>,
        prev: (CacheKey, Arc<CacheEntry>),
    ) -> Result<(CacheKey, Arc<CacheEntry>), ExecError> {
        let layers = &args.params.retouch.layers;
        if layers.is_empty() {
            return Ok(prev);
        }
        let warp = self.liquify_warp(args.params);
        let skin = layers.iter().any(is_skin_stack_layer);
        let has_r02 = layers.iter().any(is_r02_layer);
        let has_r03 = layers.iter().any(is_r03_layer);
        let features = layers.iter().any(is_feature_layer);
        if self.feature_analysis.is_none()
            && (features
                || (skin && Self::has_unsupported_retouch(args.params, false))
                || (!skin && warp.is_none()))
        {
            self.warn_once(WARN_N15_RETOUCH, "N15", "retouch analysis is unavailable");
        }
        if layers.iter().any(|layer| {
            !(is_skin_stack_layer(layer)
                || is_feature_layer(layer)
                || warp.is_some()
                    && matches!(
                        layer["type"].as_str(),
                        Some("liquify_face" | "liquify_manual")
                    ))
        }) {
            self.warn_once(WARN_N15_RETOUCH, "N15", "retouch layer type is not wired");
        }
        let skin_ctx = args.skin.filter(|_| skin);
        let features = features && self.feature_analysis.is_some();
        let warp = warp.filter(|warp| !warp.is_identity());
        if skin_ctx.is_none() && !features && warp.is_none() {
            return Ok(prev);
        }
        let CachePayload::Cpu(rgb) = &prev.1.payload else {
            return Err(ExecError::Other("N15 needs f32 RGB".into()));
        };
        let mut ext = self
            .feature_analysis
            .as_ref()
            .map_or_else(Vec::new, |a| a.key.to_vec());
        if let Some(faces) = &self.faces {
            ext.extend_from_slice(&crate::analysis::parsing::faceset_hash(faces));
        }
        ext.extend_from_slice(&FEATURE_IMPL_VERSION.to_le_bytes());
        if let Some(ctx) = skin_ctx {
            ext.extend_from_slice(b"R01");
            if has_r02 {
                ext.extend_from_slice(b"R02");
            }
            if has_r03 {
                ext.extend_from_slice(b"R03");
                ext.extend_from_slice(&TONE_IMPL_VERSION.to_le_bytes());
                ext.extend_from_slice(&self.max_delta_l.to_le_bytes());
            }
            ext.extend_from_slice(&ctx.l0_size[0].to_le_bytes());
            ext.extend_from_slice(&ctx.l0_size[1].to_le_bytes());
            ext.extend_from_slice(&ctx.guide_ctx);
            ext.extend_from_slice(&params_hash(args.params, &["masks"]));
        }
        if let Some(warp) = warp {
            ext.extend_from_slice(b"R05");
            ext.extend_from_slice(warp.key());
        }
        let key = cache_key(
            desc,
            &params_hash(args.params, desc.sections),
            &[prev.0],
            &ext,
            args.roi,
            args.level,
            args.quality,
            args.ctx,
        );
        let result =
            self.run_cached_node(desc, key, args.level, args.session, args.cancel, || {
                let skin_pixels = if let Some(ctx) = skin_ctx {
                    self.run_skin_pass(args, rgb, ctx)?
                } else {
                    None
                };
                let owned;
                let patches = if !features {
                    &[][..]
                } else if let Some(patches) = args.feature_patches {
                    patches
                } else {
                    let src = skin_pixels.as_deref().unwrap_or(rgb);
                    owned = self.prepare_feature_patches(
                        args.params,
                        args.level,
                        args.full_size,
                        args.cancel,
                        |roi| Ok(copy_rgb_roi(src, args.roi, roi)),
                    )?;
                    &owned
                };
                if skin_pixels.is_none() && patches.is_empty() && warp.is_none() {
                    return Ok(CacheEntry::new(
                        CachePayload::Cpu(Arc::clone(rgb)),
                        size_of_val(&**rgb) as u64,
                        desc.id,
                        args.level,
                        String::new(),
                    ));
                }
                let mut result = skin_pixels.unwrap_or_else(|| rgb.to_vec());
                apply_feature_patches(&mut result, args.roi, patches);
                if let Some(warp) = warp {
                    let warped = warp
                        .resample(
                            result.as_chunks::<3>().0,
                            args.roi,
                            args.roi,
                            args.level,
                            LiquifyFilter::from(args.quality),
                        )
                        .map_err(|err| ExecError::Other(err.to_string()))?;
                    result = warped.into_flattened();
                }
                Ok(CacheEntry::new(
                    CachePayload::Cpu(result.into()),
                    size_of_val(&**rgb) as u64,
                    desc.id,
                    args.level,
                    String::new(),
                ))
            })?;
        Ok((key, result))
    }

    #[allow(clippy::too_many_lines)]
    fn run_skin_pass(
        &self,
        args: &PreN17Args<'_>,
        rgb: &[f32],
        skin_ctx: &SkinContext<'_>,
    ) -> Result<Option<Vec<f32>>, ExecError> {
        if !Self::needs_skin_context(args.params) {
            return Ok(None);
        }
        let read_rgb = |region: RenderRegion| -> Result<Vec<[f32; 3]>, SkinError> {
            if region.level == args.level
                && region.x >= args.roi.x
                && region.y >= args.roi.y
                && region.x.saturating_add(region.w) <= args.roi.x.saturating_add(args.roi.w)
                && region.y.saturating_add(region.h) <= args.roi.y.saturating_add(args.roi.h)
            {
                return slice_rgb_region(rgb, args.roi, region);
            }
            (skin_ctx.read_rgb)(region)
        };

        self.with_prepared_skin(args, skin_ctx, &read_rgb, |_, stack| {
            let out = stack
                .render(region_of(args.roi, args.level))
                .map_err(skin_to_exec)?;
            Ok(Some(out.into_flattened()))
        })
    }

    /// Prepares the skin stack in DEC-074 order. `observe` gets the R01 part and the end of the
    /// stack, which renders and measures everything from the N15 input to after `skin_tone`.
    #[allow(clippy::too_many_lines)] // Keep mask and layer readers alive for the prepared stack.
    fn with_prepared_skin<T>(
        &self,
        args: &PreN17Args<'_>,
        skin_ctx: &SkinContext<'_>,
        read_rgb: &(dyn Fn(RenderRegion) -> Result<Vec<[f32; 3]>, SkinError> + Sync),
        observe: impl FnOnce(&PreparedSkin<'_>, &PreparedTone<'_>) -> Result<T, ExecError>,
    ) -> Result<T, ExecError> {
        let mut blemish_layers = Vec::new();
        let mut dark_circle_layers = Vec::new();
        let mut tone_layers = Vec::new();
        let mut decoded_layers = Vec::new();
        for layer in &args.params.retouch.layers {
            if is_blemish_layer(layer) {
                if let Ok(parsed) =
                    serde_json::from_value::<BlemishLayerParams>(layer["params"].clone())
                    && parsed.validate().is_ok()
                {
                    blemish_layers.push((parsed, layer));
                }
            } else if is_dark_circle_layer(layer) {
                if let Ok(parsed) =
                    serde_json::from_value::<DarkCircleParams>(layer["params"].clone())
                    && parsed.validate().is_ok()
                {
                    dark_circle_layers.push((parsed, layer));
                }
            } else if is_r03_layer(layer) {
                if let Ok(Some(parsed)) = decode_tone_layer(layer) {
                    tone_layers.push((parsed, layer));
                }
            } else if is_skin_layer(layer)
                && let Ok(parsed) = decode_skin_layer(layer)
            {
                decoded_layers.push((parsed, layer));
            }
        }
        let coords: &dyn CoordMap = self
            .feature_analysis
            .as_ref()
            .map_or(&skin_ctx.map_l0 as &dyn CoordMap, |a| a.coords.as_ref());
        let full_roi = Roi {
            x: 0,
            y: 0,
            w: skin_ctx.l0_size[0],
            h: skin_ctx.l0_size[1],
        };
        let bindings = self.faces.as_ref().map(|set| {
            let mut seen = HashSet::new();
            let all_raw = blemish_layers
                .iter()
                .map(|(_, r)| *r)
                .chain(dark_circle_layers.iter().map(|(_, r)| *r))
                .chain(tone_layers.iter().map(|(_, r)| *r))
                .chain(decoded_layers.iter().map(|(_, r)| *r));
            let references: Vec<_> = all_raw
                .filter_map(|raw| {
                    let reference = &raw["face_ref"];
                    let id = skin_face_id(reference)?;
                    let [x, y, w, h] =
                        serde_json::from_value(reference["bboxNorm"].clone()).unwrap_or([0.0; 4]);
                    seen.insert(id).then_some((id, RectN { x, y, w, h }))
                })
                .collect();
            match_faces(&references, set, 0.5)
                .into_iter()
                .collect::<HashMap<_, _>>()
        });
        let resolve_face = |raw: &serde_json::Value| {
            self.faces.as_ref().and_then(|set| {
                let reference = &raw["face_ref"];
                let id = reference["faceId"].as_str()?;
                if let Some(index) = id.strip_prefix("legacy:") {
                    return set.faces.get(index.parse::<usize>().ok()?);
                }
                let bound = bindings
                    .as_ref()?
                    .get(&skin_face_id(reference)?)?
                    .as_ref()?;
                set.faces.iter().find(|face| face.face_id == *bound)
            })
        };

        // DEC-074 order: blemish -> dark_circle -> skin_redness -> skin_even ->
        // R01 (skin_smooth -> dnb_manual) -> skin_tone.
        let base_inputs = SkinInputs {
            frame: skin_ctx.l0_size,
            input_key: self.skin_input_key(args, skin_ctx),
            analysis: self.feature_analysis.as_ref(),
            coords,
            read_rgb,
            cancel: args.cancel,
        };

        let mut blemish_edits = Vec::with_capacity(blemish_layers.len());
        for (parsed, raw) in &blemish_layers {
            let enabled = raw["enabled"].as_bool().unwrap_or(true);
            let opacity =
                u8::try_from(raw["opacity"].as_u64().unwrap_or(100).min(100)).unwrap_or(100);
            if let Some(face) = resolve_face(raw) {
                blemish_edits.push(BlemishEdit {
                    face,
                    params: parsed,
                    opacity,
                    enabled,
                });
            }
        }
        let prepared_blemish = if blemish_edits.is_empty() {
            None
        } else {
            Some(
                self.blemish
                    .prepare_stack(base_inputs, &blemish_edits)
                    .map_err(skin_to_exec)?,
            )
        };
        let after_blemish_read = |region: RenderRegion| -> Result<Vec<[f32; 3]>, SkinError> {
            if let Some(ref blemish) = prepared_blemish {
                blemish.render(region)
            } else {
                read_rgb(region)
            }
        };
        let dc_inputs = SkinInputs {
            input_key: prepared_blemish
                .as_ref()
                .map_or(base_inputs.input_key, PreparedBlemishStack::key),
            read_rgb: &after_blemish_read,
            ..base_inputs
        };

        let mut dc_edits = Vec::with_capacity(dark_circle_layers.len());
        for (parsed, raw) in &dark_circle_layers {
            let enabled = raw["enabled"].as_bool().unwrap_or(true);
            let opacity =
                u8::try_from(raw["opacity"].as_u64().unwrap_or(100).min(100)).unwrap_or(100);
            if let Some(face) = resolve_face(raw) {
                dc_edits.push(DarkCircleEdit {
                    face,
                    params: parsed,
                    canonical_roi: face_canonical_roi(face, coords, skin_ctx.l0_size),
                    opacity,
                    enabled,
                });
            }
        }
        let prepared_dc = if dc_edits.is_empty() {
            None
        } else {
            Some(
                self.dark_circle
                    .prepare(dc_inputs, &dc_edits)
                    .map_err(skin_to_exec)?,
            )
        };
        let after_dc_read = |region: RenderRegion| -> Result<Vec<[f32; 3]>, SkinError> {
            if let Some(ref dc) = prepared_dc {
                dc.render(region)
            } else {
                after_blemish_read(region)
            }
        };

        let mut tone_edits = Vec::with_capacity(tone_layers.len());
        for (parsed, raw) in &tone_layers {
            let face = resolve_face(raw);
            tone_edits.push(ToneEdit {
                layer: Some(parsed),
                face,
                canonical_roi: face.map_or(full_roi, |f| {
                    tone_canonical_roi(f, self.feature_analysis.as_ref(), coords, skin_ctx.l0_size)
                }),
                opacity: u8::try_from(raw["opacity"].as_u64().unwrap_or(100).min(100))
                    .unwrap_or(100),
                enabled: raw["enabled"].as_bool().unwrap_or(true),
                automatic: raw["auto"].as_bool().unwrap_or(false),
            });
        }
        let after_dc = SkinInputs {
            input_key: prepared_dc
                .as_ref()
                .map_or(dc_inputs.input_key, PreparedDarkCircle::key),
            read_rgb: &after_dc_read,
            ..base_inputs
        };
        let pre_smooth = self
            .skin_tone
            .prepare_pre_smooth(
                ToneInputs {
                    source: after_dc,
                    // Without R02 the source is the N15 input: do not read it twice.
                    n15_input: (prepared_blemish.is_some() || prepared_dc.is_some())
                        .then_some(base_inputs),
                    max_delta_l: self.max_delta_l,
                },
                &tone_edits,
            )
            .map_err(skin_to_exec)?;
        let pre_smooth_read = |region: RenderRegion| pre_smooth.render(region);

        let needs_masks = decoded_layers
            .iter()
            .any(|(_, raw)| raw["mask"]["ref"].is_string());
        let masks = if needs_masks {
            decode_masks(args.params)?
        } else {
            Vec::new()
        };
        let evaluator = if needs_masks {
            Some(self.mask_evaluator(args, &skin_ctx.map_l0, skin_ctx.guide, skin_ctx.guide_ctx)?)
        } else {
            None
        };

        let mut brush_readers: Vec<Option<(CacheKey, BoxedAlpha<'_>)>> =
            Vec::with_capacity(decoded_layers.len());
        for (_, raw) in &decoded_layers {
            if let Some(mask_id) = raw["mask"]["ref"].as_str()
                && let Some(mask) = masks.iter().find(|m| m.id == mask_id)
                && let Some(eval) = evaluator.as_ref()
            {
                let mut hash = blake3::Hasher::new();
                hash.update(b"n15-skin-mask-ref-v1");
                hash.update(&skin_ctx.guide_ctx);
                serde_json::to_writer(
                    &mut hash,
                    &(
                        &mask.base,
                        &mask.components,
                        mask.refine,
                        mask.feather,
                        mask.invert,
                        mask.opacity,
                    ),
                )
                .map_err(|e| ExecError::Other(e.to_string()))?;
                if let Some(a) = self.feature_analysis.as_ref().filter(|_| uses_ai(mask)) {
                    hash.update(&a.key);
                }
                let mask_key = CacheKey(*hash.finalize().as_bytes());
                let reader: BoxedAlpha<'_> = Box::new(move |region: RenderRegion| {
                    let pixels = if reads_pixels(mask) {
                        pre_smooth_read(region)?
                    } else {
                        Vec::new()
                    };
                    let filtered = eval.filtered(mask, region, &pixels).map_err(exec_to_skin)?;
                    let (w, h) = (region.w as usize, region.h as usize);
                    Ok(finish(
                        &Plane {
                            w,
                            h,
                            data: filtered.to_vec(),
                        },
                        mask,
                        region.level,
                        region.level,
                        [0, 0, w, h],
                    )
                    .data)
                });
                brush_readers.push(Some((mask_key, reader)));
            } else {
                brush_readers.push(None);
            }
        }

        let mut edits = Vec::with_capacity(decoded_layers.len());
        for ((parsed, raw), brush) in decoded_layers.iter().zip(&brush_readers) {
            let mut enabled = raw["enabled"].as_bool().unwrap_or(true);
            let opacity =
                u8::try_from(raw["opacity"].as_u64().unwrap_or(100).min(100)).unwrap_or(100);
            let automatic = raw["auto"].as_bool().unwrap_or(false);
            let face = resolve_face(raw);
            enabled &= raw["face_ref"].is_null() || face.is_some();
            let (target, canonical_roi) = if let Some((key, reader)) = brush.as_ref() {
                let roi = face.map_or(full_roi, |f| {
                    face_canonical_roi(f, coords, skin_ctx.l0_size)
                });
                (
                    SkinTarget::Brush {
                        face,
                        key: *key,
                        alpha: reader.as_ref(),
                    },
                    roi,
                )
            } else if raw["mask"]["ref"].is_string() {
                enabled = false;
                (SkinTarget::WholeImage, full_roi)
            } else if let Some(face) = face {
                (
                    SkinTarget::Face(face),
                    face_canonical_roi(face, coords, skin_ctx.l0_size),
                )
            } else {
                (SkinTarget::WholeImage, full_roi)
            };
            edits.push(SkinEdit {
                layer: parsed,
                target,
                canonical_roi,
                opacity,
                enabled,
                automatic,
            });
        }

        let inputs = SkinInputs {
            input_key: pre_smooth.key(),
            read_rgb: &pre_smooth_read,
            ..base_inputs
        };
        let skin = self.skin.prepare(inputs, &edits).map_err(skin_to_exec)?;
        let smooth_read = |region: RenderRegion| Ok(skin.render(region, false)?.pixels);
        let stack = self
            .skin_tone
            .prepare_post_smooth(
                ToneInputs {
                    source: SkinInputs {
                        input_key: skin.key(),
                        read_rgb: &smooth_read,
                        ..base_inputs
                    },
                    n15_input: Some(base_inputs),
                    max_delta_l: self.max_delta_l,
                },
                &tone_edits,
            )
            .map_err(skin_to_exec)?;
        observe(&skin, &stack)
    }

    fn skin_input_key(&self, args: &PreN17Args<'_>, skin_ctx: &SkinContext<'_>) -> CacheKey {
        let mut h = blake3::Hasher::new();
        h.update(b"n15-skin-input-v1");
        h.update(args.ctx.source_fast_hash.as_bytes());
        h.update(args.ctx.decoder_version.as_bytes());
        h.update(&skin_ctx.seed_revision.to_le_bytes());
        h.update(&skin_ctx.l0_size[0].to_le_bytes());
        h.update(&skin_ctx.l0_size[1].to_le_bytes());
        h.update(&params_hash(
            args.params,
            &[
                "wb", "profile", "exposure", "tone", "curve", "presence", "hsl", "grading", "look",
                "denoise", "sharpen", "heal", "masks", "demosaic", "lens",
            ],
        ));
        if let Some((_, ext)) = self.color_for(args.params) {
            h.update(ext);
        }
        if !self.denoise_ext.is_empty() {
            h.update(&self.denoise_ext);
        }
        if let Some(look) = args.look {
            h.update(&look.key_ext);
        }
        if let Some(local) = args.local {
            h.update(&local.key_ext);
        }
        if let Some(analysis) = &self.feature_analysis {
            h.update(&analysis.key);
        }
        CacheKey(*h.finalize().as_bytes())
    }

    fn prepare_feature_patches(
        &self,
        params: &DevelopParams,
        level: u8,
        full_size: (u32, u32),
        cancel: &CancellationToken,
        mut read_rgb: impl FnMut(Roi) -> Result<Vec<f32>, ExecError>,
    ) -> Result<Vec<FeaturePatch>, ExecError> {
        let Some(analysis) = &self.feature_analysis else {
            return Ok(Vec::new());
        };
        let layers = feature_edits(analysis, params);
        if layers.is_empty() {
            return Ok(Vec::new());
        }
        let oklab = OklabWork::new().map_err(|e| ExecError::Other(e.to_string()))?;
        let mut prepared_faces = HashMap::new();
        let mut patches = Vec::new();
        for (_, face, layer, opacity) in layers {
            if cancel.is_cancelled() {
                return Err(ExecError::Cancelled);
            }
            let Some(roi) = feature_roi(face, level, full_size) else {
                continue;
            };
            let crop = match prepared_faces.entry(face.id) {
                std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
                std::collections::hash_map::Entry::Vacant(entry) => {
                    let rgb = read_rgb(roi)?;
                    entry.insert(
                        self.prepare_feature_crop(analysis, face, roi, level, rgb, &oklab, cancel)?,
                    )
                }
            };
            if let Some(patch) = crop.apply(layer, opacity, &oklab, &patches)?.0 {
                patches.push(patch);
            }
        }
        if cancel.is_cancelled() {
            return Err(ExecError::Cancelled);
        }
        Ok(patches)
    }

    #[allow(clippy::too_many_arguments, clippy::cast_precision_loss)]
    fn prepare_feature_crop(
        &self,
        analysis: &FeatureAnalysis,
        face: &FeatureFace,
        roi: Roi,
        level: u8,
        rgb: Vec<f32>,
        oklab: &OklabWork,
        cancel: &CancellationToken,
    ) -> Result<FeatureCrop, ExecError> {
        let region = RenderRegion {
            level,
            x: roi.x,
            y: roi.y,
            w: roi.w,
            h: roi.h,
        };
        let mask = |class| {
            analysis
                .mask_at(class, Some(&face.id), region, cancel)
                .map(|(_, alpha)| alpha)
                .map_err(|err| match err {
                    ParseError::Cancelled => ExecError::Cancelled,
                    other => ExecError::Other(other.to_string()),
                })
        };
        let union = |classes: &[MaskClass]| -> Result<Vec<f32>, ExecError> {
            let mut alpha = mask(classes[0])?;
            for &class in &classes[1..] {
                for (a, b) in alpha.iter_mut().zip(mask(class)?) {
                    *a = (*a).max(b);
                }
            }
            Ok(alpha.into_iter().map(|v| f32::from(v) / 255.0).collect())
        };
        let [sclera, iris, eye, teeth, mouth_inner, lips] = [
            union(&[MaskClass::ScleraL, MaskClass::ScleraR])?,
            union(&[MaskClass::IrisL, MaskClass::IrisR])?,
            union(&[MaskClass::EyeL, MaskClass::EyeR])?,
            union(&[MaskClass::Teeth])?,
            union(&[MaskClass::MouthInner])?,
            union(&[MaskClass::LipUpper, MaskClass::LipLower])?,
        ];
        let scale = 2_f32.powi(-i32::from(level));
        let to_local = |[x, y]: [f32; 2]| [x * scale - roi.x as f32, y * scale - roi.y as f32];
        let lips_outer: Vec<_> = face.lips_outer.iter().copied().map(to_local).collect();
        let irises = face
            .irises
            .iter()
            .map(|circle| {
                let [cx, cy] = to_local([circle.cx, circle.cy]);
                IrisCircle {
                    cx,
                    cy,
                    radius: circle.radius * scale,
                }
            })
            .collect();
        let key = feature_stats_key(analysis, face.id, region, &rgb);
        let prepared = self.cached_feature_stats(key, level, cancel, || {
            let masks = FeatureMasks {
                sclera: &sclera,
                iris: &iris,
                eye: &eye,
                teeth: &teeth,
                mouth_inner: &mouth_inner,
                lips: &lips,
            };
            prepare(
                key,
                &feature_oklab(oklab, &rgb),
                [roi.w, roi.h],
                masks,
                &lips_outer,
                face.iod_px * scale,
            )
        })?;
        let low_teeth_confidence = analysis
            .masks
            .plane(MaskClass::Teeth, Some(&face.id))
            .is_some_and(|plane| plane.low_confidence);
        Ok(FeatureCrop {
            roi,
            rgb,
            prepared,
            sclera,
            iris,
            eye,
            teeth,
            mouth_inner,
            lips,
            lips_outer,
            irises,
            low_teeth_confidence,
        })
    }

    fn cached_feature_stats(
        &self,
        key: FeatureStatsKey,
        level: u8,
        cancel: &CancellationToken,
        compute: impl FnOnce() -> Result<PreparedFeatures, PrepareError>,
    ) -> Result<Arc<PreparedFeatures>, ExecError> {
        let mut stats = self
            .feature_stats
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if cancel.is_cancelled() {
            return Err(ExecError::Cancelled);
        }
        let slot = (key.face_id, level);
        if let Some(entry) = stats.get(&slot).filter(|entry| entry.key == key) {
            return Ok(Arc::clone(entry));
        }
        let entry = Arc::new(compute().map_err(|err| ExecError::Other(err.to_string()))?);
        if cancel.is_cancelled() {
            return Err(ExecError::Cancelled);
        }
        stats.insert(slot, Arc::clone(&entry));
        Ok(entry)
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
        if args.skip_n04n || (p.denoise.luma == 0 && p.denoise.chroma == 0) {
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
            // Auto and explicit HQ can share the full-size estimate while selecting different
            // chroma gains at preview levels on the half-size pyramid.
            &params_hash(p, &["denoise", "demosaic.method"]),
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

    fn step_n04r(
        &self,
        desc: &NodeDesc,
        args: &PreN17Args<'_>,
        prev: (CacheKey, Arc<CacheEntry>),
    ) -> Result<(CacheKey, Arc<CacheEntry>), ExecError> {
        if args.params.heal.ops.is_empty() {
            return Ok(prev);
        }
        let CachePayload::Cpu(rgba) = &prev.1.payload else {
            return Err(ExecError::Other("N04R needs f32 RGBA input".into()));
        };
        let owned;
        let patches = match args.heal {
            HealRender::Preview {
                l0,
                exif,
                pyramid_gen,
            } => {
                owned = self.preview_patches(args, l0, exif, pyramid_gen, rgba)?;
                &owned
            }
            HealRender::Export(patches) => patches,
            HealRender::Skip => return Ok(prev),
        };
        let ext = patches.key_ext();
        if ext.is_empty() {
            return Ok(prev);
        }
        let key = cache_key(
            desc,
            &params_hash(args.params, desc.sections),
            &[prev.0],
            &ext,
            args.roi,
            args.level,
            args.quality,
            args.ctx,
        );
        let entry =
            self.run_cached_node(desc, key, args.level, args.session, args.cancel, || {
                let mut output = rgba.to_vec();
                patches.apply(&mut output, args.roi);
                Ok(CacheEntry::new(
                    CachePayload::Cpu(Arc::from(output)),
                    prev.1.bytes,
                    desc.id,
                    args.level,
                    String::new(),
                ))
            })?;
        Ok((key, entry))
    }

    fn preview_patches(
        &self,
        args: &PreN17Args<'_>,
        l0: (u32, u32),
        exif: Orientation,
        pyramid_gen: u64,
        rgba: &[f32],
    ) -> Result<PatchSet, ExecError> {
        let upstream = |level, quality, dims| {
            self.heal_input_key(
                args.params,
                args.ctx,
                level,
                quality,
                dims,
                pyramid_gen,
                b"linear",
            )
        };
        if args.level > 0 && args.quality == Quality::Settled {
            let plan = HealPlan::new(
                args.params,
                l0,
                exif,
                0,
                upstream(0, Quality::Export, l0),
                args.cancel,
            )?;
            if let Some(cached) = plan.cached_l0(&self.heal_cache, args.level) {
                return Ok(cached);
            }
        }

        let plan = HealPlan::new(
            args.params,
            l0,
            exif,
            args.level,
            upstream(args.level, args.quality, args.full_size),
            args.cancel,
        )?;
        plan.resolve(args.roi, &self.heal_cache, args.cancel, |roi| {
            crop_rgba(rgba, args.roi, roi)
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn heal_input_key(
        &self,
        params: &DevelopParams,
        ctx: &RenderCtx,
        level: u8,
        quality: Quality,
        dims: (u32, u32),
        pyramid_gen: u64,
        source_tag: &[u8],
    ) -> CacheKey {
        // The cache key describes logical N04N pixels. ROI reads of those same pixels (preview
        // or export) share patches, independently of their downstream tile, display, or warp.
        let full = Roi {
            x: 0,
            y: 0,
            w: dims.0,
            h: dims.1,
        };
        let seed = seed_cache_key(
            ctx,
            level,
            full,
            pyramid_gen,
            source_tag,
            dims.0 as usize * dims.1 as usize * 4,
        );
        let Some(desc) = self.registry.get(NodeId("N04N")) else {
            return seed;
        };
        let cpu = RenderCtx {
            adapter: AdapterClass::Cpu,
            display_profile: None,
            ..ctx.clone()
        };
        let quality = if level == 0 && quality == Quality::Settled {
            Quality::Export
        } else {
            quality
        };
        let mut ext = self.denoise_ext.clone();
        if self.config.cfa.is_some() {
            ext.extend_from_slice(&params_hash(params, &["demosaic"]));
        }
        cache_key(
            desc,
            &params_hash(params, desc.sections),
            &[seed],
            &ext,
            full,
            level,
            quality,
            &cpu,
        )
    }

    fn step_n05(
        &self,
        desc: &NodeDesc,
        p: &DevelopParams,
        args: &PreN17Args<'_>,
        in_keys: &[CacheKey],
        in_entries: &[Arc<CacheEntry>],
        profile: Option<&ResolvedProfile>,
    ) -> Result<(CacheKey, Arc<CacheEntry>), ExecError> {
        if let Some((src, ext)) = self.color_for(p) {
            if p.wb.mode == WbMode::Auto && self.auto_color.is_none() {
                self.warn_once(
                    WARN_N05_AUTO_WB,
                    "N05",
                    "auto WB statistics were not supplied; using as-shot",
                );
            }
            let ext = color_key_ext(ext, profile);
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
                    WhiteBalanceNode(Arc::clone(src)).run_cpu_with_profile(
                        p,
                        &node_input(in_entries, args),
                        profile,
                    )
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

    #[allow(clippy::too_many_arguments)]
    fn step_n06(
        &self,
        desc: &NodeDesc,
        p: &DevelopParams,
        args: &PreN17Args<'_>,
        in_keys: &[CacheKey],
        in_entries: &[Arc<CacheEntry>],
        prev: (CacheKey, Arc<CacheEntry>),
        profile: Option<&ResolvedProfile>,
    ) -> Result<(CacheKey, Arc<CacheEntry>), ExecError> {
        let Some((src, ext)) = self.color_for(p) else {
            return Ok(prev);
        };
        let ext = color_key_ext(ext, profile);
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
                ColorBaseNode(Arc::clone(src)).run_cpu_with_profile(
                    p,
                    &node_input(in_entries, args),
                    profile,
                )
            })?;
        Ok((key, entry))
    }

    #[allow(clippy::too_many_arguments)]
    fn step_n07(
        &self,
        desc: &NodeDesc,
        p: &DevelopParams,
        args: &PreN17Args<'_>,
        in_keys: &[CacheKey],
        in_entries: &[Arc<CacheEntry>],
        prev: (CacheKey, Arc<CacheEntry>),
        profile: Option<&ResolvedProfile>,
    ) -> Result<(CacheKey, Arc<CacheEntry>), ExecError> {
        let base_ev = effective_base_ev(self.exposure.0, profile);
        let exposure = ExposureNode(base_ev);
        if exposure.is_identity(p) {
            return Ok(prev);
        }
        let ext = base_ev.key_bytes();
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
                exposure.run_cpu(p, node_input(in_entries, args))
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
        let mut ext = self.config.long_edge_l0.to_le_bytes().to_vec();
        if let Some((_, key)) = args.presence_prep {
            ext.extend_from_slice(&key.0);
        }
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
                self.presence.run_prepared(
                    p,
                    &node_input(in_entries, args),
                    args.presence_prep.map(|(prep, _)| prep),
                    is_sub_roi,
                )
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
        let Some(PreparedLook { resolved, key_ext }) = args.look else {
            return Ok(prev);
        };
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
        let key = cache_key(
            desc,
            &params_hash(p, desc.sections),
            &keys,
            key_ext,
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
                let skin = self.look_skin_plane(resolved, args)?;
                let mut out = vec![0.0f32; src.len()];
                out.par_chunks_mut(LOOK_CHUNK_PX * 3)
                    .enumerate()
                    .try_for_each(|(chunk_idx, dst_chunk)| {
                        if args.cancel.is_cancelled() {
                            return Err(ExecError::Cancelled);
                        }
                        let start = chunk_idx * LOOK_CHUNK_PX * 3;
                        let src_chunk = &src[start..start + dst_chunk.len()];
                        for (i, (dst, s)) in dst_chunk
                            .chunks_exact_mut(3)
                            .zip(src_chunk.chunks_exact(3))
                            .enumerate()
                        {
                            let offset = start + 3 * i;
                            let weight = skin
                                .as_ref()
                                .map(|plane| f32::from(plane[offset / 3]) / 255.0);
                            let x = [s[0], s[1], s[2]];
                            let out = if let Some(x11) = x11_slice {
                                resolved.apply_with_color_stack(
                                    x,
                                    [x11[offset], x11[offset + 1], x11[offset + 2]],
                                    weight,
                                )
                            } else {
                                resolved.apply(x, weight)
                            };
                            dst.copy_from_slice(&out);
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

    fn resolve_look(&self, look: &Look) -> LookResolved {
        let (resolved, missing) = LookResolved::from_look(look, |id| {
            self.config.lut_loader.as_ref().and_then(|load| load(id))
        });
        if !missing.is_empty() && look.amount != 0 {
            self.warn_once(
                WARN_N13_LUT,
                "N13",
                "requested film_sim/lut_id could not be loaded (no LUT loader or missing LUT)",
            );
        }
        resolved
    }

    fn prepare_look(&self, look: &Look, resolved: LookResolved) -> Option<PreparedLook> {
        (!resolved.is_identity()).then(|| {
            let skin_key = self
                .look_skin_analysis()
                .filter(|_| resolved.skin_protect > 0.0)
                .map(|analysis| &analysis.key);
            PreparedLook {
                key_ext: resolved.render_key(look, skin_key),
                resolved,
            }
        })
    }

    fn look_skin_analysis(&self) -> Option<&FeatureAnalysis> {
        self.feature_analysis.as_ref().filter(|analysis| {
            let masks = &analysis.masks.global;
            masks.contains_key(&MaskClass::FaceSkin) || masks.contains_key(&MaskClass::BodySkin)
        })
    }

    fn look_skin_plane(
        &self,
        look: &LookResolved,
        args: &PreN17Args<'_>,
    ) -> Result<Option<Vec<u8>>, ExecError> {
        let Some(analysis) = self
            .look_skin_analysis()
            .filter(|_| look.skin_protect > 0.0)
        else {
            return Ok(None);
        };
        let refine = MaskRefine::new(
            analysis.coords.as_ref(),
            analysis.source_size_l0,
            analysis.guide.as_ref(),
        );
        let Roi { x, y, w, h } = args.roi;
        let region = RenderRegion {
            level: args.level,
            x,
            y,
            w,
            h,
        };
        refine
            .mask_at(
                &analysis.masks,
                MaskClass::SkinAll,
                None,
                region,
                args.cancel,
            )
            .map(Some)
            .map_err(|err| match err {
                ParseError::Cancelled => ExecError::Cancelled,
                other => ExecError::Other(other.to_string()),
            })
    }
}

struct PreparedLook {
    resolved: LookResolved,
    key_ext: [u8; 32],
}

type BoxedAlpha<'a> = Box<dyn Fn(RenderRegion) -> Result<Vec<f32>, SkinError> + Sync + 'a>;

type SkinRgbReader<'a> = dyn Fn(RenderRegion) -> Result<Vec<[f32; 3]>, SkinError> + Sync + 'a;

struct SkinContext<'a> {
    l0_size: [u32; 2],
    seed_revision: u64,
    map_l0: GeomMap,
    guide: &'a NeutralGuide<'a>,
    guide_ctx: [u8; 32],
    read_rgb: &'a SkinRgbReader<'a>,
}

#[derive(Clone)]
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
    skip_n04n: bool,
    tone_grid: Option<(&'a BilateralGrid, &'a [u8; 32])>,
    presence_prep: Option<(&'a PresencePrepared, &'a CacheKey)>,
    look: Option<&'a PreparedLook>,
    local: Option<&'a LocalPrep<'a>>,
    effects: Option<&'a EffectsView>,
    effects_light: Option<&'a GlobalData<LinearImage>>,
    feature_patches: Option<&'a [FeaturePatch]>,
    skin: Option<&'a SkinContext<'a>>,
    heal: HealRender<'a>,
}

/// N14 inputs of one image, level and parameter set.
struct LocalPrep<'a> {
    /// Geometry at L0.
    map: GeomMap,
    guide: NeutralGuide<'a>,
    guide_ctx: [u8; 32],
    /// By index in the mask list.
    alpha: Vec<LocalAlpha>,
    haze: Option<(Arc<DehazePrepared>, u8)>,
    noise: Option<NoiseModel>,
    key_ext: [u8; 32],
}

/// Where the alpha of a mask comes from.
enum LocalAlpha {
    /// The mask changes nothing at this quality.
    Unused,
    Zero,
    /// Evaluated in each ROI, whose halo covers refine and feather.
    Tile,
    /// Filtered over the whole image at this coarser level.
    Image(u8, Plane),
}

fn region_of(Roi { x, y, w, h }: Roi, level: u8) -> RenderRegion {
    RenderRegion { level, x, y, w, h }
}

/// `args` for the whole image at the coarser `level`.
fn coarse_args<'a>(
    args: &PreN17Args<'a>,
    image: &LinearImage,
    level: u8,
    heal: HealRender<'a>,
) -> PreN17Args<'a> {
    let roi = Roi {
        x: 0,
        y: 0,
        w: image.w,
        h: image.h,
    };
    let seed_rgba: Arc<[f32]> = flatten_rgba(&image.data).into();
    PreN17Args {
        roi,
        full_size: (image.w, image.h),
        level,
        seed_key: seed_cache_key(args.ctx, level, roi, 0, &args.seed_key.0, seed_rgba.len()),
        seed_rgba,
        skip_n04n: false,
        tone_grid: None,
        presence_prep: None,
        local: None,
        effects: None,
        effects_light: None,
        feature_patches: None,
        skin: None,
        heal,
        ..*args
    }
}

#[derive(Clone, Copy)]
enum HealRender<'a> {
    Preview {
        l0: (u32, u32),
        exif: Orientation,
        pyramid_gen: u64,
    },
    Export(&'a PatchSet),
    Skip,
}

/// The same S ↔ O mapping for the full-size image: masks measure in L0 pixels at every level.
fn geom_at_l0(map: &GeomMap, l0: (u32, u32)) -> GeomMap {
    let diagonal = |(w, h): (u32, u32)| f64::from(w).hypot(f64::from(h));
    let lens = map.lens.clone().map(|mut lens| {
        // The calibration radius is proportional to the image diagonal.
        lens.r_norm_px *= diagonal(l0) / diagonal(map.src_size);
        lens
    });
    GeomMap {
        src_size: l0,
        lens,
        ..*map
    }
}

fn source_orientation(params: &DevelopParams, combined: Orientation) -> Orientation {
    Orientation::of_image(&params.geometry, 1)
        .inverse()
        .compose(combined)
}

fn crop_rgba(src: &[f32], outer: Roi, roi: Roi) -> Result<Vec<f32>, ExecError> {
    if src.len() != outer.w as usize * outer.h as usize * 4
        || roi.x < outer.x
        || roi.y < outer.y
        || roi.x + roi.w > outer.x + outer.w
        || roi.y + roi.h > outer.y + outer.h
    {
        return Err(ExecError::Other("N04R ROI outside N04N input".into()));
    }
    let width = roi.w as usize * 4;
    let mut data = Vec::with_capacity(width * roi.h as usize);
    for y in roi.y - outer.y..roi.y - outer.y + roi.h {
        let start = (y as usize * outer.w as usize + (roi.x - outer.x) as usize) * 4;
        data.extend_from_slice(&src[start..start + width]);
    }
    Ok(data)
}

fn downsample_to_level(src: &LinearImage, from: u8, to: u8) -> std::borrow::Cow<'_, LinearImage> {
    (from..to).fold(std::borrow::Cow::Borrowed(src), |image, _| {
        std::borrow::Cow::Owned(crate::pyramid::downsample2x(&image))
    })
}

fn l3_source_image<'a>(
    src: &'a LinearImage,
    level: u8,
    pyramid: Option<&'a PreviewPyramid>,
) -> Result<std::borrow::Cow<'a, LinearImage>, ExecError> {
    if let Some(l3) = pyramid.and_then(|p| p.level(EFFECTS_GLOBAL_LEVEL)) {
        return Ok(std::borrow::Cow::Borrowed(l3));
    }
    if level > EFFECTS_GLOBAL_LEVEL {
        return Err(ExecError::Other("N16 needs a full L3 image".into()));
    }
    Ok(downsample_to_level(src, level, EFFECTS_GLOBAL_LEVEL))
}

fn rgb_entry_to_linear(entry: &CacheEntry, w: u32, h: u32) -> Result<LinearImage, ExecError> {
    let CachePayload::Cpu(rgb) = &entry.payload else {
        return Err(ExecError::Other("N15 L3 output is not f32 RGB".into()));
    };
    let expected = (w as usize)
        .checked_mul(h as usize)
        .and_then(|n| n.checked_mul(3))
        .ok_or_else(|| ExecError::Other("N15 L3 dimensions overflow".into()))?;
    if rgb.len() != expected {
        return Err(ExecError::Other("N15 L3 RGB buffer size mismatch".into()));
    }
    Ok(LinearImage {
        w,
        h,
        data: rgb
            .as_chunks::<3>()
            .0
            .iter()
            .map(|&[r, g, b]| [r, g, b, 1.0])
            .collect(),
    })
}

// Use the same coarse pre-N10 level for both routes. Estimating percentiles after
// resampling the full-resolution N09 result can select a different airlight.
#[cfg(not(feature = "patent-review-filters"))]
fn downsample_presence(src: &LinearImage, from: u8, to: u8) -> std::borrow::Cow<'_, LinearImage> {
    downsample_to_level(src, from, to)
}

fn preview_args<'a>(
    src: &LinearImage,
    req: &PreviewRequest<'a>,
    heal: HealRender<'a>,
) -> PreN17Args<'a> {
    let roi = Roi {
        x: 0,
        y: 0,
        w: src.w,
        h: src.h,
    };
    let seed_rgba: Arc<[f32]> = Arc::from(flatten_rgba(&src.data));
    let seed_key = seed_cache_key(
        req.ctx,
        req.level,
        roi,
        req.pyramid_gen,
        b"linear",
        seed_rgba.len(),
    );
    PreN17Args {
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
        skip_n04n: false,
        tone_grid: None,
        presence_prep: None,
        look: None,
        local: None,
        effects: None,
        effects_light: None,
        feature_patches: None,
        skin: None,
        heal,
    }
}

fn is_skin_layer(layer: &serde_json::Value) -> bool {
    matches!(layer["type"].as_str(), Some("skin_smooth" | "dnb_manual"))
}

fn is_blemish_layer(layer: &serde_json::Value) -> bool {
    layer["type"].as_str() == Some("blemish")
}

fn is_dark_circle_layer(layer: &serde_json::Value) -> bool {
    layer["type"].as_str() == Some("dark_circle")
}

fn is_r02_layer(layer: &serde_json::Value) -> bool {
    is_blemish_layer(layer) || is_dark_circle_layer(layer)
}

fn is_r03_layer(layer: &serde_json::Value) -> bool {
    matches!(
        layer["type"].as_str(),
        Some("skin_redness" | "skin_even" | "skin_tone")
    )
}

fn is_skin_stack_layer(layer: &serde_json::Value) -> bool {
    is_skin_layer(layer) || is_r02_layer(layer) || is_r03_layer(layer)
}

fn skin_face_id(reference: &serde_json::Value) -> Option<FaceId> {
    u64::from_str_radix(reference["faceId"].as_str()?, 16)
        .ok()
        .map(FaceId)
}

fn skin_to_exec(err: SkinError) -> ExecError {
    match err {
        SkinError::Cancelled => ExecError::Cancelled,
        other => ExecError::Other(other.to_string()),
    }
}

fn exec_to_skin(err: ExecError) -> SkinError {
    match err {
        ExecError::Cancelled => SkinError::Cancelled,
        other => SkinError::Source(other.to_string()),
    }
}

fn slice_rgb_region(
    rgb: &[f32],
    outer: Roi,
    region: RenderRegion,
) -> Result<Vec<[f32; 3]>, SkinError> {
    if region.x < outer.x
        || region.y < outer.y
        || region.x.saturating_add(region.w) > outer.x.saturating_add(outer.w)
        || region.y.saturating_add(region.h) > outer.y.saturating_add(outer.h)
    {
        return Err(SkinError::Region);
    }
    let pixels = rgb.as_chunks::<3>().0;
    let outer_w = outer.w as usize;
    if pixels.len() != outer_w.saturating_mul(outer.h as usize) {
        return Err(SkinError::Region);
    }
    let mut out = Vec::with_capacity(region.w as usize * region.h as usize);
    let dx = (region.x - outer.x) as usize;
    let dy = (region.y - outer.y) as usize;
    let w = region.w as usize;
    for y in dy..dy + region.h as usize {
        let start = y * outer_w + dx;
        out.extend_from_slice(&pixels[start..start + w]);
    }
    Ok(out)
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]
fn upsample_rgb_region(
    src_rgb: &[f32],
    src_dims: (u32, u32),
    src_level: u8,
    region: RenderRegion,
) -> Result<Vec<[f32; 3]>, SkinError> {
    let pixels = src_rgb.as_chunks::<3>().0;
    let (sw, sh) = (src_dims.0 as usize, src_dims.1 as usize);
    if sw == 0 || sh == 0 || pixels.len() != sw * sh {
        return Err(SkinError::Region);
    }
    let scale = 2_f32.powi(i32::from(region.level) - i32::from(src_level));
    let max_x = (sw - 1) as f32;
    let max_y = (sh - 1) as f32;
    let mut out = Vec::with_capacity(region.w as usize * region.h as usize);
    for y in region.y..region.y + region.h {
        let sy = ((y as f32 + 0.5) * scale - 0.5).clamp(0.0, max_y);
        let y0 = sy as usize;
        let y1 = (y0 + 1).min(sh - 1);
        let fy = sy - y0 as f32;
        for x in region.x..region.x + region.w {
            let sx = ((x as f32 + 0.5) * scale - 0.5).clamp(0.0, max_x);
            let x0 = sx as usize;
            let x1 = (x0 + 1).min(sw - 1);
            let fx = sx - x0 as f32;
            let p00 = pixels[y0 * sw + x0];
            let p10 = pixels[y0 * sw + x1];
            let p01 = pixels[y1 * sw + x0];
            let p11 = pixels[y1 * sw + x1];
            let mut c = [0.0_f32; 3];
            for i in 0..3 {
                let top = p00[i] + (p10[i] - p00[i]) * fx;
                let bot = p01[i] + (p11[i] - p01[i]) * fx;
                c[i] = top + (bot - top) * fy;
            }
            out.push(c);
        }
    }
    Ok(out)
}

fn feature_stats_key(
    analysis: &FeatureAnalysis,
    face_id: FaceId,
    region: RenderRegion,
    rgb: &[f32],
) -> FeatureStatsKey {
    // The same source crop can have different cache tags in preview and export.
    let mut hash = blake3::Hasher::new();
    for value in [
        region.x,
        region.y,
        region.w,
        region.h,
        u32::from(region.level),
    ] {
        hash.update(&value.to_le_bytes());
    }
    hash.update(bytemuck::cast_slice(rgb));
    FeatureStatsKey {
        mask: analysis.key,
        face_id,
        input: *hash.finalize().as_bytes(),
        impl_version: FEATURE_IMPL_VERSION,
    }
}

#[allow(clippy::cast_precision_loss)]
fn rasterize_lips(roi: Roi, polygon: &[[f32; 2]]) -> Vec<f32> {
    if polygon.len() < 3 {
        return Vec::new();
    }
    (0..roi.h)
        .flat_map(|y| (0..roi.w).map(move |x| [x as f32 + 0.5, y as f32 + 0.5]))
        .map(|point| f32::from(signed_distance_polygon(polygon, point) <= 0.0))
        .collect()
}

fn is_feature_layer(layer: &serde_json::Value) -> bool {
    matches!(
        layer["type"].as_str(),
        Some("eye_enhance" | "teeth_whiten" | "lip_color")
    )
}

fn feature_layer_order(layer: DecodedFeatureLayer) -> Option<u8> {
    match layer {
        DecodedFeatureLayer::EyeEnhance(p) if p.brighten != 0 || p.vessel != 0 || p.detail != 0 => {
            Some(0)
        }
        DecodedFeatureLayer::TeethWhiten(p) if p.amount != 0 => Some(1),
        DecodedFeatureLayer::LipColor(p) if p.saturation != 0 || p.hue != 0 || p.gloss != 0 => {
            Some(2)
        }
        _ => None,
    }
}

fn expand_feature_roi(roi: Roi, halo: u32, full: (u32, u32)) -> Roi {
    let x = roi.x.saturating_sub(halo);
    let y = roi.y.saturating_sub(halo);
    let right = roi.x.saturating_add(roi.w).saturating_add(halo).min(full.0);
    let bottom = roi.y.saturating_add(roi.h).saturating_add(halo).min(full.1);
    Roi {
        x,
        y,
        w: right.saturating_sub(x),
        h: bottom.saturating_sub(y),
    }
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]
fn feature_roi(face: &FeatureFace, level: u8, full: (u32, u32)) -> Option<Roi> {
    if !face.iod_px.is_finite() || face.iod_px <= 0.0 {
        return None;
    }
    let step = 1u32.checked_shl(u32::from(level))?;
    let src = face.source_roi;
    let x = src.x / step;
    let y = src.y / step;
    let w = src.x.saturating_add(src.w).div_ceil(step).saturating_sub(x);
    let h = src.y.saturating_add(src.h).div_ceil(step).saturating_sub(y);
    if x >= full.0 || y >= full.1 || w == 0 || h == 0 {
        return None;
    }
    // Cover the shared eye stats margin, the detail dilation+feather+clamp and
    // the gloss neighborhood. Recursive normalized blur is evaluated once on this crop.
    let halo = (0.3 * face.iod_px / step as f32).ceil() as u32;
    Some(expand_feature_roi(
        Roi { x, y, w, h },
        halo.saturating_add(2),
        full,
    ))
}

fn copy_rgb_roi(rgb: &[f32], outer: Roi, inner: Roi) -> Vec<f32> {
    let mut pixels = Vec::with_capacity(inner.w as usize * inner.h as usize * 3);
    for y in inner.y..inner.y + inner.h {
        let start = ((y - outer.y) as usize * outer.w as usize + (inner.x - outer.x) as usize) * 3;
        pixels.extend_from_slice(&rgb[start..][..inner.w as usize * 3]);
    }
    pixels
}

struct FeaturePatch {
    roi: Roi,
    changes: Vec<(u32, u32, [f32; 3])>,
}

fn apply_feature_patches(rgb: &mut [f32], roi: Roi, patches: &[FeaturePatch]) {
    let (right, bottom) = (roi.x + roi.w, roi.y + roi.h);
    for patch in patches {
        let bounds = patch.roi;
        if bounds.x >= right
            || bounds.y >= bottom
            || bounds.x + bounds.w <= roi.x
            || bounds.y + bounds.h <= roi.y
        {
            continue;
        }
        for &(x, y, px) in &patch.changes {
            if (roi.x..right).contains(&x) && (roi.y..bottom).contains(&y) {
                let i = ((y - roi.y) as usize * roi.w as usize + (x - roi.x) as usize) * 3;
                rgb[i..][..3].copy_from_slice(&px);
            }
        }
    }
}

fn feature_edits<'a>(
    analysis: &'a FeatureAnalysis,
    params: &DevelopParams,
) -> Vec<(u8, &'a FeatureFace, DecodedFeatureLayer, f32)> {
    let mut layers = Vec::new();
    for layer in &params.retouch.layers {
        if !is_feature_layer(layer) || layer["enabled"].as_bool() == Some(false) {
            continue;
        }
        let opacity =
            u8::try_from(layer["opacity"].as_u64().unwrap_or(100).min(100)).unwrap_or(100);
        if opacity == 0 {
            continue;
        }
        let Some(layer_params) = decode_layer(layer).ok().flatten() else {
            continue;
        };
        let Some(id) = layer["face_ref"]["faceId"]
            .as_str()
            .and_then(|id| u64::from_str_radix(id, 16).ok())
        else {
            continue;
        };
        if let Some(order) = feature_layer_order(layer_params)
            && let Some(face) = analysis.faces.iter().find(|face| face.id == FaceId(id))
        {
            layers.push((order, face, layer_params, f32::from(opacity) / 100.0));
        }
    }
    layers.sort_by_key(|&(order, ..)| order);
    layers
}

/// The changed pixels and the cap hits of one feature layer.
type AppliedFeature = (Option<FeaturePatch>, Vec<(CapHit, u32)>);

struct FeatureCrop {
    roi: Roi,
    rgb: Vec<f32>,
    prepared: Arc<PreparedFeatures>,
    sclera: Vec<f32>,
    iris: Vec<f32>,
    eye: Vec<f32>,
    teeth: Vec<f32>,
    mouth_inner: Vec<f32>,
    lips: Vec<f32>,
    lips_outer: Vec<[f32; 2]>,
    irises: Vec<IrisCircle>,
    low_teeth_confidence: bool,
}

#[allow(clippy::cast_possible_truncation)] // Oklab f32 carries the image pixels.
fn feature_oklab(oklab: &OklabWork, rgb: &[f32]) -> Vec<[f32; 3]> {
    rgb.chunks_exact(3)
        .map(|p| {
            oklab
                .from_work([p[0], p[1], p[2]].map(f64::from))
                .map(|c| c as f32)
        })
        .collect()
}

impl FeatureCrop {
    #[allow(clippy::cast_possible_truncation)]
    fn apply(
        &self,
        layer: DecodedFeatureLayer,
        opacity: f32,
        oklab: &OklabWork,
        patches: &[FeaturePatch],
    ) -> Result<AppliedFeature, ExecError> {
        let Roi { x, y, w, h } = self.roi;
        let mut rgb = self.rgb.clone();
        apply_feature_patches(&mut rgb, self.roi, patches);
        let before = feature_oklab(oklab, &rgb);
        let mut lab = before.clone();
        let err = |e: FeatureError| ExecError::Other(e.to_string());
        let hits = match layer {
            DecodedFeatureLayer::EyeEnhance(p) => {
                EyeEnhancer::new()
                    .map_err(err)?
                    .apply_prepared(
                        &self.prepared,
                        &mut lab,
                        &EyeInput {
                            width: w,
                            height: h,
                            sclera: &self.sclera,
                            iris: &self.iris,
                            eye: &self.eye,
                            irises: &self.irises,
                        },
                        &p,
                        opacity,
                    )
                    .map_err(err)?
                    .cap_hits
            }
            DecodedFeatureLayer::TeethWhiten(p) => {
                TeethWhitener::new()
                    .map_err(err)?
                    .apply(
                        &self.prepared.stats,
                        &mut lab,
                        &TeethInput {
                            width: w,
                            height: h,
                            teeth: &self.teeth,
                            mouth_inner: &self.mouth_inner,
                            low_confidence: self.low_teeth_confidence,
                        },
                        p,
                        opacity,
                    )
                    .map_err(err)?
                    .cap_hits
            }
            DecodedFeatureLayer::LipColor(p) => {
                let lips_outer = rasterize_lips(self.roi, &self.lips_outer);
                LipColorer::new()
                    .map_err(err)?
                    .apply(
                        &self.prepared.stats,
                        &mut lab,
                        &LipInput {
                            width: w,
                            height: h,
                            lips: &self.lips,
                            lips_outer: &lips_outer,
                        },
                        p,
                        opacity,
                    )
                    .map_err(err)?
                    .cap_hits
            }
        };
        let mut changes = Vec::new();
        for (i, (p, orig)) in lab.into_iter().zip(before).enumerate() {
            if p.map(f32::to_bits) != orig.map(f32::to_bits) {
                let px = oklab.to_work(p.map(f64::from)).map(|c| c as f32);
                changes.push((x + (i % w as usize) as u32, y + (i / w as usize) as u32, px));
            }
        }
        Ok((
            (!changes.is_empty()).then_some(FeaturePatch {
                roi: self.roi,
                changes,
            }),
            hits,
        ))
    }

    fn cap_activity(
        &self,
        layer: DecodedFeatureLayer,
        hits: Vec<(CapHit, u32)>,
    ) -> impl Iterator<Item = CapActivity> + '_ {
        hits.into_iter().map(move |(cap, hits)| {
            let mask = match cap {
                CapHit::ScleraLMax | CapHit::ScleraCFloor => &self.sclera,
                CapHit::IrisContrast => &self.iris,
                CapHit::TeethLMax | CapHit::TeethBFloor => &self.teeth,
                CapHit::Gamut => match layer {
                    DecodedFeatureLayer::EyeEnhance(_) => &self.eye,
                    DecodedFeatureLayer::TeethWhiten(_) => &self.teeth,
                    DecodedFeatureLayer::LipColor(_) => &self.lips,
                },
            };
            let pixels = u32::try_from(mask.iter().filter(|&&alpha| alpha > 0.0).count())
                .unwrap_or(u32::MAX);
            CapActivity { cap, hits, pixels }
        })
    }

    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    fn observation(
        &self,
        work: &OklabWork,
        after: &[f32],
        cap_activity: Vec<CapActivity>,
        scale: f32,
    ) -> ObservationCrop {
        let before = feature_oklab(work, &self.rgb);
        let after = feature_oklab(work, after);
        let w = self.roi.w;
        let h = self.roi.h;
        let nearest = |p: u32, len: u32| (((p as f32 + 0.5) / scale) as u32).min(len - 1);
        let mut out = ObservationCrop {
            before: Vec::new(),
            after: Vec::new(),
            sclera: Vec::new(),
            iris: Vec::new(),
            teeth: Vec::new(),
            lips: Vec::new(),
            vessel_weight: Vec::new(),
            cap_activity,
        };
        for y in 0..((h as f32 * scale).round() as u32).max(1) {
            let sy = nearest(y, h);
            for x in 0..((w as f32 * scale).round() as u32).max(1) {
                let sx = nearest(x, w);
                let src = (sy * w + sx) as usize;
                out.before.push(before[src]);
                out.after.push(after[src]);
                out.sclera.push(self.sclera[src]);
                out.iris.push(self.iris[src]);
                out.teeth.push(self.teeth[src]);
                out.lips.push(self.lips[src]);
                let weight = self
                    .prepared
                    .eye_roi
                    .and_then(|roi| {
                        let x = sx.checked_sub(roi.origin[0])?;
                        let y = sy.checked_sub(roi.origin[1])?;
                        if x >= roi.source_size[0] || y >= roi.source_size[1] {
                            return None;
                        }
                        let vx = x * roi.size[0] / roi.source_size[0];
                        let vy = y * roi.size[1] / roi.source_size[1];
                        self.prepared
                            .stats
                            .vesselness
                            .get((vy * roi.size[0] + vx) as usize)
                            .copied()
                    })
                    .map_or(0.0, vesselness_from_bits);
                out.vessel_weight.push(weight * self.sclera[src]);
            }
        }
        out
    }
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

pub(crate) fn effects_non_neutral(e: &Effects) -> bool {
    has_pixel_effects(e) || has_light_effects(e)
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

pub(crate) fn geom_map_key_ext(map: &GeomMap, filter: WarpFilter) -> [u8; 32] {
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
    hash_lens(&mut h, map);
    *h.finalize().as_bytes()
}

/// The part of `map` between frames S and O, which crop and perspective do not touch.
fn hash_source_frame(h: &mut blake3::Hasher, map: &GeomMap) {
    h.update(bytemuck::bytes_of(&[map.src_size.0, map.src_size.1]));
    for v in map.orient.m.as_flattened() {
        h.update(&v.to_le_bytes());
    }
    hash_lens(h, map);
}

/// Resolved optics used by A01. Crop, perspective and creative edits are excluded.
#[must_use]
pub fn analysis_lens_hash(map: &GeomMap) -> [u8; 32] {
    let mut hash = blake3::Hasher::new();
    hash_lens(&mut hash, map);
    hash.update(bytemuck::bytes_of(&VignetteParamsGpu::of_lens(
        map.lens.as_ref(),
        map.src_size,
    )));
    *hash.finalize().as_bytes()
}

fn hash_lens(h: &mut blake3::Hasher, map: &GeomMap) {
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
    cancel: CancellationToken,
    demosaic: Option<DemosaicNode>,
    n04n_applied: bool,
    tone_grid: Option<(Arc<BilateralGrid>, [u8; 32])>,
    presence_prep: Option<(PresencePrepared, CacheKey)>,
    look: Option<PreparedLook>,
    feature_patches: Option<Vec<FeaturePatch>>,
    heal_plan: Option<(Orientation, Arc<HealPlan>)>,
    /// S ↔ O of the export at L0.
    geometry: Option<GeomMap>,
    effects_view: Option<EffectsView>,
    effects_light: Option<Arc<GlobalData<LinearImage>>>,
    local_prep: Option<LocalPrep<'static>>,
    skin_guide: Option<(NeutralGuide<'static>, [u8; 32])>,
    /// Shared GPU develop chain for N05…N13 export tiles; falls back to CPU on `None` or failure.
    gpu: Option<Arc<Mutex<DevelopGpu>>>,
    gpu_working: Option<(DevelopWorking, ExportGrids)>,
}

impl DevelopTileSource {
    /// Enables GPU execution for pre-N17 colour/tone/presence/sharpen stages through the shared
    /// [`DevelopGpu`], keeping the CPU path as fallback.
    #[must_use]
    pub fn with_gpu(mut self, gpu: Arc<Mutex<DevelopGpu>>) -> Self {
        self.set_gpu(Some(gpu));
        self
    }

    /// Replaces or clears the GPU device (for example after device-lost recovery).
    pub fn set_gpu(&mut self, gpu: Option<Arc<Mutex<DevelopGpu>>>) {
        self.gpu = gpu;
        self.gpu_working = None;
    }

    /// Supplies the export geometry for masks and effects. Pass the final N17 map, including
    /// the output resize, so N16 can resolve its grain footprint and light-pass `D_V` before
    /// rendering tiles.
    #[must_use]
    pub fn with_geometry(mut self, map: &GeomMap) -> Self {
        let l0 = self.l0_dims();
        self.geometry = Some(geom_at_l0(map, l0));
        let need_effects = has_pixel_effects(&self.params.effects)
            || (self.executor.fx_light && has_light_effects(&self.params.effects));
        self.effects_view = need_effects.then(|| {
            self.executor
                .effects_view(&self.params, map, self.level, l0)
        });
        self
    }

    fn l0_dims(&self) -> (u32, u32) {
        let (w, h) = self.source.dims();
        let scale = 1 << self.level.min(4);
        (w.saturating_mul(scale), h.saturating_mul(scale))
    }

    /// Whether N04N will be run once on the full-frame linear image instead of per tile.
    fn runs_full_frame_denoise(&self) -> bool {
        self.executor.denoise.is_some()
            && (self.params.denoise.luma > 0 || self.params.denoise.chroma > 0)
            && (matches!(self.source, ExportSource::Linear(_))
                || (self.level == 0
                    && self.params.exposure.hl_reconstruct == HlReconstruct::Opposed))
    }

    /// Required pre-N17 halo in source pixels at L0 for `ExportRender::pre_n17_halo`.
    #[must_use]
    pub fn pre_n17_halo(&self) -> u32 {
        let halo = self.executor.pre_n17_halo(&self.params);
        if self.runs_full_frame_denoise()
            && let Some(desc) = self.executor.registry.get(NodeId("N04N"))
        {
            return halo.saturating_sub((desc.halo_px_at_l0)(&self.params));
        }
        halo
    }

    /// Materializes `ExportSource::Raw` once when `hl_reconstruct = opposed` needs a full N04
    /// frame, so tiles do not repeat full-frame demosaic.
    fn ensure_full_raw_if_opposed(&mut self) -> Result<(), ExecError> {
        if !matches!(self.source, ExportSource::Raw(_))
            || self.level != 0
            || self.params.exposure.hl_reconstruct != HlReconstruct::Opposed
        {
            return Ok(());
        }
        let (w, h) = self.source.dims();
        let full = Roi { x: 0, y: 0, w, h };
        let rgba = self.extract_roi(full)?;
        let (data, tail) = rgba.as_chunks::<4>();
        if data.len() != w as usize * h as usize || !tail.is_empty() {
            return Err(ExecError::Other("N04 is not full size".into()));
        }
        self.source = ExportSource::Linear(Arc::new(LinearImage {
            w,
            h,
            data: data.to_vec(),
        }));
        self.demosaic = None;
        Ok(())
    }

    /// Applies N04N once to the full linear source, eliminating repeated full-frame and haloed
    /// per-tile wavelet passes. Call after the pre-N04N analyses.
    #[allow(clippy::too_many_lines)]
    fn ensure_full_denoise(&mut self) -> Result<(), ExecError> {
        if self.n04n_applied || !self.runs_full_frame_denoise() {
            return Ok(());
        }
        self.ensure_full_raw_if_opposed()?;
        let Some(model) = self.executor.config.noise_model.clone() else {
            return Ok(());
        };
        if self.params.denoise.mode == DenoiseMode::Ai {
            self.executor.warn_once(
                WARN_N04N_AI_FALLBACK,
                "N04N",
                "AI denoise backend is not wired; using classic denoise fallback",
            );
        }
        let algo = self.executor.config.cfa.map(|cfa| {
            resolve_algo(
                self.params.demosaic.method,
                cfa,
                Quality::Export,
                self.level,
                false,
            )
            .0
        });
        let resolved =
            DenoiseResolved::from_params(&self.params.denoise, u32::from(self.level), model, algo);
        if resolved.is_identity() {
            self.n04n_applied = true;
            return Ok(());
        }
        let ExportSource::Linear(ref mut linear) = self.source else {
            return Ok(());
        };
        if self.cancel.is_cancelled() {
            return Err(ExecError::Cancelled);
        }
        let span = debug_span!(
            "node",
            id = "N04N",
            level = self.level,
            cache = "miss",
            ms = field::Empty
        );
        let _entered = span.enter();
        let start = Instant::now();
        let (w, h) = (linear.w, linear.h);
        let mut ran_gpu = false;
        if let Some(gpu_handle) = self.gpu.clone() {
            let scales = 6_u32.saturating_sub(u32::from(self.level)).max(1);
            let halo = ((1_u32 << scales.max(2)) - 1) * 2;
            let cancel = &self.cancel;
            let gpu_res = {
                let img = Arc::make_mut(linear);
                let gpu = gpu_handle.lock().unwrap_or_else(PoisonError::into_inner);
                gpu.denoise_tiled(
                    &mut img.data,
                    (w, h),
                    u32::from(self.level),
                    halo,
                    |s, d| resolved.gpu_params(s, d),
                    || cancel.is_cancelled(),
                )
            };
            if cancel.is_cancelled() {
                return Err(ExecError::Cancelled);
            }
            match gpu_res {
                Ok(()) => ran_gpu = true,
                Err(error) => {
                    tracing::warn!(%error, "N04N GPU denoise failed, falling back to CPU");
                    if !matches!(error, DevelopError::Limit(_)) {
                        self.gpu = None;
                        self.gpu_working = None;
                    }
                }
            }
        }
        if !ran_gpu {
            let mut rgb: Vec<[f32; 3]> =
                linear.data.iter().map(|&[r, g, b, _]| [r, g, b]).collect();
            run_denoise(
                self.params.denoise.mode,
                None,
                &resolved,
                self.params.denoise.ai_strength,
                &mut rgb,
                w,
                h,
            );
            if let Some(img) = Arc::get_mut(linear) {
                for (dst, [r, g, b]) in img.data.iter_mut().zip(rgb) {
                    dst[0] = r;
                    dst[1] = g;
                    dst[2] = b;
                }
            } else {
                let data = linear
                    .data
                    .iter()
                    .zip(rgb)
                    .map(|(&[_, _, _, a], [r, g, b])| [r, g, b, a])
                    .collect();
                *linear = Arc::new(LinearImage { w, h, data });
            }
        }
        span.record("ms", start.elapsed().as_secs_f64() * 1e3);
        self.n04n_applied = true;
        Ok(())
    }

    fn extract_roi(&mut self, roi: Roi) -> Result<Arc<[f32]>, ExecError> {
        match &self.source {
            ExportSource::Linear(img) => Ok(Arc::from(slice_linear_roi(img, roi)?)),
            ExportSource::Raw(raw) => {
                let demosaic = self
                    .demosaic
                    .get_or_insert_with(|| DemosaicNode::after_open(Arc::clone(raw)));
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
        let mut tag = match &self.source {
            ExportSource::Linear(_) => b"export-linear".to_vec(),
            ExportSource::Raw(_) => {
                let mut tag = b"export-raw".to_vec();
                if let Some(n04) = self.executor.registry.get(NodeId("N04")) {
                    tag.extend_from_slice(&params_hash(&self.params, n04.sections));
                }
                tag
            }
        };
        if self.n04n_applied {
            tag.extend_from_slice(b"-n04n");
            tag.extend_from_slice(&self.executor.denoise_ext);
            tag.extend_from_slice(&params_hash(&self.params, &["denoise", "demosaic.method"]));
        }
        tag
    }

    /// Regions of the active heal ops in stored order, for [`ExportRender::heal_ops`]. The plan
    /// behind them is the one the tiles of `map` render with.
    ///
    /// [`ExportRender::heal_ops`]: crate::export::ExportRender::heal_ops
    ///
    /// # Errors
    /// Returns [`ExecError`] if a stored op is invalid, or on cancellation.
    pub fn heal_regions(&mut self, map: &GeomMap) -> Result<Vec<OpSourceRegion>, ExecError> {
        if self.params.heal.ops.is_empty() {
            return Ok(Vec::new());
        }
        Ok(self.heal_plan(map.orient)?.regions())
    }

    fn heal_plan(&mut self, orientation: Orientation) -> Result<Arc<HealPlan>, ExecError> {
        let exif = source_orientation(&self.params, orientation);
        if let Some((_, plan)) = self.heal_plan.as_ref().filter(|(o, _)| *o == exif) {
            return Ok(Arc::clone(plan));
        }
        let dims = self.source.dims();
        let l0 = self.l0_dims();
        let tag = match &self.source {
            ExportSource::Linear(_) => b"linear".to_vec(),
            ExportSource::Raw(_) => self.source_tag(),
        };
        let key = self.executor.heal_input_key(
            &self.params,
            &self.ctx,
            self.level,
            Quality::Export,
            dims,
            0,
            &tag,
        );
        let plan = Arc::new(HealPlan::new(
            &self.params,
            l0,
            exif,
            self.level,
            key,
            &self.cancel,
        )?);
        self.heal_plan = Some((exif, Arc::clone(&plan)));
        Ok(plan)
    }

    fn heal_patches(&mut self, roi: Roi, orientation: Orientation) -> Result<PatchSet, ExecError> {
        if self.params.heal.ops.is_empty() {
            return Ok(PatchSet::default());
        }
        let plan = self.heal_plan(orientation)?;
        let executor = Arc::clone(&self.executor);
        let cancel = self.cancel.clone();
        plan.resolve(roi, &executor.heal_cache, &cancel, |rect| {
            self.read_heal_input(rect)
        })
    }

    fn read_heal_input(&mut self, roi: Roi) -> Result<Vec<f32>, ExecError> {
        let full = self.source.dims();
        let halo = if self.n04n_applied {
            0
        } else {
            self.executor
                .registry
                .get(NodeId("N04N"))
                .filter(|_| {
                    self.executor.denoise.is_some()
                        && (self.params.denoise.luma > 0 || self.params.denoise.chroma > 0)
                })
                .map_or(0, |desc| (desc.halo_px_at_l0)(&self.params))
        };
        let fetch = expand_and_clamp(roi, halo, full.0, full.1);
        let seed_rgba = self.extract_roi(fetch)?;
        let tag = self.source_tag();
        let seed_key = seed_cache_key(&self.ctx, self.level, fetch, 0, &tag, seed_rgba.len());
        let (_, n04n) = self.executor.run_until_node(
            &PreN17Args {
                params: &self.params,
                ctx: &self.ctx,
                session: &self.session,
                roi: fetch,
                full_size: full,
                level: self.level,
                quality: Quality::Export,
                cancel: &self.cancel,
                seed_key,
                seed_rgba,
                skip_n04n: self.n04n_applied,
                tone_grid: None,
                presence_prep: None,
                look: None,
                local: None,
                effects: None,
                effects_light: None,
                feature_patches: None,
                skin: None,
                heal: HealRender::Skip,
            },
            NodeId("N04R"),
        )?;
        let CachePayload::Cpu(rgba) = &n04n.payload else {
            return Err(ExecError::Other("N04R needs f32 RGBA input".into()));
        };
        crop_rgba(rgba, fetch, roi)
    }

    fn ensure_tone_grid(&mut self, orientation: Orientation) -> Result<(), ExecError> {
        self.ensure_global_prep(orientation, true, false)
    }

    /// Runs image-wide preparations: raw materialization, the local-mask guide, L3 dehaze and
    /// effects fields, full-frame N04N, the tone bilateral grid, and N10 clarity (reusing N07).
    #[allow(clippy::too_many_lines)]
    fn ensure_global_prep(
        &mut self,
        orientation: Orientation,
        want_tone_grid: bool,
        want_presence_prep: bool,
    ) -> Result<(), ExecError> {
        self.ensure_full_raw_if_opposed()?;
        self.ensure_local_prep(orientation)?;

        let need_tone = want_tone_grid && self.tone_grid.is_none();
        let (clarity, dehaze) = (self.params.presence.clarity, self.params.presence.dehaze);
        let need_presence =
            want_presence_prep && self.presence_prep.is_none() && (clarity != 0 || dehaze != 0);

        let full = self.source.dims();
        let roi = Roi {
            x: 0,
            y: 0,
            w: full.0,
            h: full.1,
        };

        // L3 dehaze analysis reads the pre-N04N source and runs level-appropriate N04N at L3.
        #[cfg(not(feature = "patent-review-filters"))]
        let analysis = if need_presence && dehaze != 0 && self.params.heal.ops.is_empty() {
            Some(self.prepare_export_haze(roi)?)
        } else {
            None
        };
        #[cfg(feature = "patent-review-filters")]
        let analysis: Option<(Arc<DehazePrepared>, CacheKey)> = None;

        // N16's L3 chain runs its own level-appropriate N04N, just like preview.
        self.ensure_effects_light(orientation)?;
        self.ensure_full_denoise()?;

        let need_clarity_full = need_presence && (clarity != 0 || analysis.is_none());
        if !need_tone && !need_presence {
            return Ok(());
        }
        if !need_tone && !need_clarity_full {
            if let Some((haze, key)) = analysis {
                self.presence_prep = Some((PresencePrepared::with_haze(haze), key));
            }
            return Ok(());
        }

        let patches = self.heal_patches(roi, orientation)?;
        let seed_rgba = self.extract_roi(roi)?;
        let tag = self.source_tag();
        let seed_key = seed_cache_key(&self.ctx, self.level, roi, 0, &tag, seed_rgba.len());
        let mut n07_out: Option<(CacheKey, Arc<CacheEntry>)> = None;

        if need_tone {
            let (n07_key, n07_entry) = self.executor.run_until_node(
                &PreN17Args {
                    params: &self.params,
                    ctx: &self.ctx,
                    session: &self.session,
                    roi,
                    full_size: full,
                    level: self.level,
                    quality: Quality::Export,
                    cancel: &self.cancel,
                    seed_key,
                    seed_rgba: Arc::clone(&seed_rgba),
                    skip_n04n: self.n04n_applied,
                    tone_grid: None,
                    presence_prep: None,
                    look: None,
                    local: None,
                    effects: None,
                    effects_light: None,
                    feature_patches: None,
                    skin: None,
                    heal: HealRender::Export(&patches),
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
            if need_clarity_full {
                n07_out = Some((n07_key, n07_entry));
            }
        }

        if need_presence {
            let (prepared, key) = match (self.params.presence.clarity, analysis) {
                (0, Some((haze, key))) => (PresencePrepared::with_haze(haze), key),
                (_, analysis) => {
                    let args = PreN17Args {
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
                        skip_n04n: self.n04n_applied,
                        tone_grid: self
                            .tone_grid
                            .as_ref()
                            .map(|(grid, key)| (grid.as_ref(), key)),
                        presence_prep: None,
                        look: None,
                        local: None,
                        effects: None,
                        effects_light: None,
                        feature_patches: None,
                        skin: None,
                        heal: HealRender::Export(&patches),
                    };
                    let start = n07_out.map(|(k, e)| (NodeId("N07"), k, e));
                    let (key, entry) = self.executor.run_between(&args, start, NodeId("N10"))?;
                    let CachePayload::Cpu(rgb) = &entry.payload else {
                        return Err(ExecError::Other("N10 preparation needs f32 RGB".into()));
                    };
                    let (haze, haze_key) = analysis.unzip();
                    let mut hash = blake3::Hasher::new();
                    hash.update(&key.0);
                    if let Some(key) = haze_key {
                        hash.update(&key.0);
                    }
                    let prepared = self.executor.presence.prepare(
                        &self.params,
                        rgb,
                        roi,
                        self.level,
                        &self.cancel,
                        haze,
                    )?;
                    (prepared, CacheKey(*hash.finalize().as_bytes()))
                }
            };
            self.presence_prep = Some((prepared, key));
        }
        Ok(())
    }

    #[cfg(not(feature = "patent-review-filters"))]
    fn prepare_export_haze(
        &mut self,
        full_roi: Roi,
    ) -> Result<(Arc<DehazePrepared>, CacheKey), ExecError> {
        let full = (full_roi.w, full_roi.h);
        let level = analysis_level(full_roi.w as usize, full_roi.h as usize, self.level);
        let tag = self.source_tag();
        if level == self.level {
            let seed_rgba = self.extract_roi(full_roi)?;
            let seed_key =
                seed_cache_key(&self.ctx, self.level, full_roi, 0, &tag, seed_rgba.len());
            let args = PreN17Args {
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
                skip_n04n: false,
                tone_grid: None,
                presence_prep: None,
                look: None,
                local: None,
                effects: None,
                effects_light: None,
                feature_patches: None,
                skin: None,
                heal: HealRender::Skip,
            };
            return self.executor.prepare_presence_haze(&args, self.level);
        }
        let raw_rgba = match &self.source {
            ExportSource::Linear(_) => None,
            ExportSource::Raw(_) => Some(self.extract_roi(full_roi)?),
        };
        let owned;
        let source: &LinearImage = match &self.source {
            ExportSource::Linear(image) => image,
            ExportSource::Raw(_) => {
                let raw = raw_rgba.as_deref().unwrap_or(&[]);
                owned = LinearImage {
                    w: full_roi.w,
                    h: full_roi.h,
                    data: raw.as_chunks::<4>().0.to_vec(),
                };
                &owned
            }
        };
        let analysis = downsample_presence(source, self.level, level);
        let roi = Roi {
            x: 0,
            y: 0,
            w: analysis.w,
            h: analysis.h,
        };
        let seed_rgba = Arc::from(flatten_rgba(&analysis.data));
        let full_seed_key = seed_cache_key(
            &self.ctx,
            self.level,
            full_roi,
            0,
            &tag,
            full_roi.w as usize * full_roi.h as usize * 4,
        );
        self.executor.prepare_presence_haze(
            &PreN17Args {
                params: &self.params,
                ctx: &self.ctx,
                session: &self.session,
                roi,
                full_size: (roi.w, roi.h),
                level,
                quality: Quality::Export,
                cancel: &self.cancel,
                seed_key: seed_cache_key(
                    &self.ctx,
                    level,
                    roi,
                    0,
                    &full_seed_key.0,
                    analysis.data.len() * 4,
                ),
                seed_rgba,
                skip_n04n: false,
                tone_grid: None,
                presence_prep: None,
                look: None,
                local: None,
                effects: None,
                effects_light: None,
                feature_patches: None,
                skin: None,
                heal: HealRender::Skip,
            },
            self.level,
        )
    }

    fn ensure_local_prep(&mut self, orientation: Orientation) -> Result<(), ExecError> {
        if self.local_prep.is_some() || self.params.masks.is_empty() {
            return Ok(());
        }
        let full = self.source.dims();
        let roi = Roi {
            x: 0,
            y: 0,
            w: full.0,
            h: full.1,
        };
        let image = match &self.source {
            ExportSource::Linear(image) => Arc::clone(image),
            ExportSource::Raw(_) => Arc::new(LinearImage {
                w: full.0,
                h: full.1,
                data: self.extract_roi(roi)?.as_chunks::<4>().0.to_vec(),
            }),
        };
        let heal = HealRender::Preview {
            l0: self.l0_dims(),
            exif: source_orientation(&self.params, orientation),
            pyramid_gen: 0,
        };
        let geometry = &self.geometry;
        let prep = self.executor.prepare_local(
            &PreN17Args {
                params: &self.params,
                ctx: &self.ctx,
                session: &self.session,
                roi,
                full_size: full,
                level: self.level,
                quality: Quality::Export,
                cancel: &self.cancel,
                seed_key: seed_cache_key(&self.ctx, self.level, roi, 0, &self.source_tag(), 0),
                seed_rgba: Arc::default(),
                skip_n04n: false,
                tone_grid: None,
                presence_prep: None,
                look: self.look.as_ref(),
                local: None,
                effects: None,
                effects_light: None,
                feature_patches: None,
                skin: None,
                heal,
            },
            || {
                geometry
                    .as_ref()
                    .map(|map| geom_at_l0(map, map.src_size))
                    .ok_or_else(|| ExecError::Other("N14 needs the export geometry".into()))
            },
            || SourceLevels::new(BaseImage::Shared(image), self.level, None),
            heal,
        )?;
        self.local_prep = prep;
        Ok(())
    }

    fn ensure_skin_guide(&mut self) -> Result<(), ExecError> {
        if self.skin_guide.is_some() || !DevelopExecutor::needs_skin_context(&self.params) {
            return Ok(());
        }
        let full = self.source.dims();
        let roi = Roi {
            x: 0,
            y: 0,
            w: full.0,
            h: full.1,
        };
        let image = match &self.source {
            ExportSource::Linear(image) => Arc::clone(image),
            ExportSource::Raw(_) => Arc::new(LinearImage {
                w: full.0,
                h: full.1,
                data: self.extract_roi(roi)?.as_chunks::<4>().0.to_vec(),
            }),
        };
        let map = self.geometry.as_ref().map_or_else(
            || {
                GeomMap::of_image(
                    &crate::params::Geometry::default(),
                    &crate::compare::SourceFrame {
                        size: full,
                        exif: 1,
                        focal_35mm: None,
                    },
                    None,
                )
            },
            |m| geom_at_l0(m, self.l0_dims()),
        );
        let seed_key = seed_cache_key(&self.ctx, self.level, roi, 0, &self.source_tag(), 0);
        let dummy = PreN17Args {
            params: &self.params,
            ctx: &self.ctx,
            session: &self.session,
            roi,
            full_size: full,
            level: self.level,
            quality: Quality::Export,
            cancel: &self.cancel,
            seed_key,
            seed_rgba: Arc::default(),
            tone_grid: None,
            presence_prep: None,
            look: None,
            local: None,
            effects_light: None,
            feature_patches: None,
            effects: None,
            skin: None,
            skip_n04n: self.n04n_applied,
            heal: HealRender::Skip,
        };
        let levels = SourceLevels::new(BaseImage::Shared(image), self.level, None);
        self.skin_guide = Some(self.executor.build_neutral_guide(&dummy, &map, levels)?);
        Ok(())
    }

    fn ensure_feature_patches(&mut self, orientation: Orientation) -> Result<(), ExecError> {
        if self.feature_patches.is_some() || self.executor.feature_analysis.is_none() {
            return Ok(());
        }
        let params = self.params.clone();
        let cancel = self.cancel.clone();
        let executor = Arc::clone(&self.executor);
        let full = self.source.dims();
        let tone = ToneResolved::from_params(&params.tone, &TONE_CONSTS_V1);
        if (tone.a_h != 0.0 || tone.a_s != 0.0)
            && params.retouch.layers.iter().any(is_feature_layer)
        {
            self.ensure_tone_grid(orientation)?;
        }
        let tag = self.source_tag();
        let halo = self.pre_n17_halo();
        let patches = executor.prepare_feature_patches(
            &params,
            self.level,
            full,
            &cancel,
            |feature_roi| {
                let roi = expand_feature_roi(feature_roi, halo, full);
                let heal = self.heal_patches(roi, orientation)?;
                let seed_rgba = self.extract_roi(roi)?;
                let (_, entry) = executor.run_until_node(
                    &PreN17Args {
                        params: &params,
                        ctx: &self.ctx,
                        session: &self.session,
                        roi,
                        full_size: full,
                        level: self.level,
                        quality: Quality::Export,
                        cancel: &cancel,
                        seed_key: seed_cache_key(
                            &self.ctx,
                            self.level,
                            roi,
                            0,
                            &tag,
                            seed_rgba.len(),
                        ),
                        seed_rgba,
                        skip_n04n: self.n04n_applied,
                        tone_grid: self
                            .tone_grid
                            .as_ref()
                            .map(|(grid, key)| (grid.as_ref(), key)),
                        presence_prep: self.presence_prep.as_ref().map(|(prep, key)| (prep, key)),
                        look: self.look.as_ref(),
                        local: self.local_prep.as_ref(),
                        effects: None,
                        effects_light: None,
                        feature_patches: None,
                        skin: None,
                        heal: HealRender::Export(&heal),
                    },
                    NodeId("N15"),
                )?;
                let CachePayload::Cpu(rgb) = &entry.payload else {
                    return Err(ExecError::Other("N15 ROI needs f32 RGB".into()));
                };
                Ok(copy_rgb_roi(rgb, roi, feature_roi))
            },
        )?;
        self.feature_patches = Some(patches);
        Ok(())
    }

    fn extract_roi_rgba(&mut self, roi: Roi) -> Result<Vec<[f32; 4]>, ExecError> {
        match &self.source {
            ExportSource::Linear(img) => {
                if roi.x.saturating_add(roi.w) > img.w || roi.y.saturating_add(roi.h) > img.h {
                    return Err(ExecError::Other("ROI out of bounds".into()));
                }
                let w = roi.w as usize;
                let h = roi.h as usize;
                let mut out = Vec::new();
                out.try_reserve_exact(w.saturating_mul(h))
                    .map_err(|_| ExecError::Oom)?;
                let stride = img.w as usize;
                let x0 = roi.x as usize;
                for dy in 0..h {
                    let row = (roi.y as usize + dy) * stride + x0;
                    out.extend_from_slice(&img.data[row..row + w]);
                }
                Ok(out)
            }
            ExportSource::Raw(_) => {
                let flat = self.extract_roi(roi)?;
                Ok(flat.as_chunks::<4>().0.to_vec())
            }
        }
    }

    fn try_encode_gpu(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        enc: &mut wgpu::CommandEncoder,
        roi: Roi,
        full: (u32, u32),
    ) -> Result<Option<wgpu::Texture>, PyrError> {
        let Some(gpu_handle) = self.gpu.clone() else {
            return Ok(None);
        };
        if self.gpu_working.is_none() {
            // Export uses the shared CPU L3 preparation for glow and halation.
            if has_light_effects(&self.params.effects) {
                self.gpu = None;
                return Ok(None);
            }
            let Some(mut working) = self
                .executor
                .gpu_working(&self.params, self.level, Quality::Export)
                .map_err(exec_to_pyr)?
            else {
                self.gpu = None;
                return Ok(None);
            };
            if has_pixel_effects(&self.params.effects) {
                working.effects = self.effects_view.as_ref().and_then(|view| {
                    view.gpu_stage(
                        &self.params.effects,
                        &self.ctx.source_fast_hash,
                        self.level,
                        None,
                    )
                });
                if working.effects.is_none() {
                    self.gpu = None;
                    return Ok(None);
                }
            }
            self.ensure_full_raw_if_opposed().map_err(exec_to_pyr)?;
            self.ensure_full_denoise().map_err(exec_to_pyr)?;
            if self.cancel.is_cancelled() {
                return Err(PyrError::Cancelled);
            }
            let grids = {
                let span = debug_span!("export.gpu_grids");
                let _entered = span.enter();
                let mut gpu = gpu_handle.lock().unwrap_or_else(PoisonError::into_inner);
                gpu.prepare_export_grids([full.0, full.1], &working, |origin, size| {
                    if self.cancel.is_cancelled() {
                        return Err(DevelopError::Failed("cancelled".into()));
                    }
                    self.extract_roi_rgba(Roi {
                        x: origin[0],
                        y: origin[1],
                        w: size[0],
                        h: size[1],
                    })
                    .map_err(|e| DevelopError::Failed(e.to_string()))
                })
            };
            if self.cancel.is_cancelled() {
                return Err(PyrError::Cancelled);
            }
            match grids {
                Ok(grids) => self.gpu_working = Some((working, grids)),
                Err(err) => {
                    tracing::warn!(%err, "GPU export grids failed, falling back to CPU");
                    self.gpu = None;
                    return Ok(None);
                }
            }
        }
        let rgba = self.extract_roi_rgba(roi).map_err(exec_to_pyr)?;
        let src = upload_export_tile(device, queue, roi, &rgba, "develop pre-n17 raw tile");
        let Some((working, grids)) = self.gpu_working.as_ref() else {
            return Ok(None);
        };
        let encoded = {
            let mut gpu = gpu_handle.lock().unwrap_or_else(PoisonError::into_inner);
            gpu.encode_export_tile(enc, &src, working, [roi.x, roi.y], grids)
        };
        match encoded {
            Ok(tex) => Ok(Some(tex)),
            Err(err) => {
                tracing::warn!(%err, "GPU export tile failed, falling back to CPU");
                self.gpu = None;
                self.gpu_working = None;
                Ok(None)
            }
        }
    }

    fn run_export_pre_n17(
        &self,
        args: &PreN17Args<'_>,
        orientation: Orientation,
        source_tag: &[u8],
    ) -> Result<(CacheKey, Arc<CacheEntry>), ExecError> {
        let Some((guide, guide_ctx)) = &self.skin_guide else {
            return self.executor.run_pre_n17(args);
        };
        let l0 = self.l0_dims();
        let map_l0 = self.geometry.as_ref().map_or_else(
            || {
                GeomMap::of_image(
                    &crate::params::Geometry::default(),
                    &crate::compare::SourceFrame {
                        size: l0,
                        exif: 1,
                        focal_35mm: None,
                    },
                    None,
                )
            },
            |map| geom_at_l0(map, l0),
        );
        let skin_heal = if self.params.heal.ops.is_empty() {
            HealRender::Skip
        } else {
            HealRender::Preview {
                l0,
                exif: source_orientation(&self.params, orientation),
                pyramid_gen: 0,
            }
        };
        let halo = self.pre_n17_halo();
        let read_rgb = |region: RenderRegion| -> Result<Vec<[f32; 3]>, SkinError> {
            let (image, level) = (region.level..=4)
                .find_map(|level| Some((guide.levels.get(level)?, level)))
                .ok_or(SkinError::Region)?;
            let size = (image.w, image.h);
            let roi = if region.level == self.level {
                expand_feature_roi(
                    Roi {
                        x: region.x,
                        y: region.y,
                        w: region.w,
                        h: region.h,
                    },
                    halo,
                    size,
                )
            } else {
                Roi {
                    x: 0,
                    y: 0,
                    w: image.w,
                    h: image.h,
                }
            };
            let seed_rgba: Arc<[f32]> =
                Arc::from(slice_linear_roi(image, roi).map_err(exec_to_skin)?);
            let seed_key = seed_cache_key(&self.ctx, level, roi, 0, source_tag, seed_rgba.len());
            let (_, entry) = self
                .executor
                .run_until_node(
                    &PreN17Args {
                        roi,
                        full_size: size,
                        level,
                        seed_key,
                        seed_rgba,
                        tone_grid: args.tone_grid.filter(|_| region.level == self.level),
                        feature_patches: None,
                        heal: skin_heal,
                        ..args.clone()
                    },
                    NodeId("N15"),
                )
                .map_err(exec_to_skin)?;
            let CachePayload::Cpu(rgb) = &entry.payload else {
                return Err(SkinError::Source("N15 skin input needs f32 RGB".into()));
            };
            if level == region.level {
                slice_rgb_region(rgb, roi, region)
            } else {
                upsample_rgb_region(rgb, size, level, region)
            }
        };
        let skin = SkinContext {
            l0_size: [l0.0, l0.1],
            seed_revision: 0,
            map_l0,
            guide,
            guide_ctx: *guide_ctx,
            read_rgb: &read_rgb,
        };
        self.executor.run_pre_n17(&PreN17Args {
            skin: Some(&skin),
            ..args.clone()
        })
    }

    fn ensure_effects_light(&mut self, orientation: Orientation) -> Result<(), ExecError> {
        if self.effects_light.is_some()
            || !self.executor.fx_light
            || !has_light_effects(&self.params.effects)
        {
            return Ok(());
        }
        let full = self.source.dims();
        let full_roi = Roi {
            x: 0,
            y: 0,
            w: full.0,
            h: full.1,
        };
        let view_size = self
            .effects_view
            .as_ref()
            .map_or_else(|| self.l0_dims(), |v| v.view_size);
        let owned;
        let (src_img, seed_tag): (&LinearImage, Vec<u8>) = match &self.source {
            ExportSource::Linear(img) => (img, b"linear".to_vec()),
            ExportSource::Raw(_) => {
                owned = LinearImage {
                    w: full.0,
                    h: full.1,
                    data: self.extract_roi(full_roi)?.as_chunks::<4>().0.to_vec(),
                };
                (&owned, self.source_tag())
            }
        };
        let l3_img = l3_source_image(src_img, self.level, None)?;
        let heal = HealRender::Preview {
            l0: self.l0_dims(),
            exif: source_orientation(&self.params, orientation),
            pyramid_gen: 0,
        };
        let local_map = (!self.params.masks.is_empty())
            .then_some(self.geometry.as_ref())
            .flatten();
        self.effects_light = self.executor.prepare_effects_light(
            l3_img.as_ref(),
            &seed_tag,
            0,
            &self.params,
            &self.ctx,
            &self.session,
            full_roi,
            self.level,
            Quality::Export,
            view_size,
            self.look.as_ref(),
            local_map,
            None,
            heal,
            &self.cancel,
        )?;
        Ok(())
    }
}

impl TileSource for DevelopTileSource {
    fn encode(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        enc: &mut wgpu::CommandEncoder,
        tile: &ExportTile,
    ) -> Result<wgpu::Texture, PyrError> {
        if self.cancel.is_cancelled() {
            return Err(PyrError::Cancelled);
        }
        let roi = tile.source_roi;
        let full = self.source.dims();
        if self.gpu.is_some()
            && let Some(tex) = self.try_encode_gpu(device, queue, enc, roi, full)?
        {
            return Ok(tex);
        }
        let is_sub_roi = roi.x != 0 || roi.y != 0 || roi.w != full.0 || roi.h != full.1;
        let tone = ToneResolved::from_params(&self.params.tone, &TONE_CONSTS_V1);
        let has_skin = DevelopExecutor::needs_skin_context(&self.params);
        let want_tone_grid = (is_sub_roi || has_skin) && (tone.a_h != 0.0 || tone.a_s != 0.0);
        self.ensure_global_prep(tile.orientation, want_tone_grid, true)
            .map_err(exec_to_pyr)?;
        self.ensure_skin_guide().map_err(exec_to_pyr)?;
        self.ensure_feature_patches(tile.orientation)
            .map_err(exec_to_pyr)?;
        let patches = self
            .heal_patches(roi, tile.orientation)
            .map_err(exec_to_pyr)?;
        let seed_rgba = self.extract_roi(roi).map_err(exec_to_pyr)?;
        let tag = self.source_tag();
        let seed_key = seed_cache_key(&self.ctx, self.level, roi, 0, &tag, seed_rgba.len());
        let tone_grid_ref = self
            .tone_grid
            .as_ref()
            .map(|(grid, key)| (grid.as_ref(), key));
        let (_, pre_entry) = self
            .run_export_pre_n17(
                &PreN17Args {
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
                    skip_n04n: self.n04n_applied,
                    tone_grid: tone_grid_ref,
                    presence_prep: self.presence_prep.as_ref().map(|(prep, key)| (prep, key)),
                    look: self.look.as_ref(),
                    local: self.local_prep.as_ref(),
                    effects: self.effects_view.as_ref(),
                    effects_light: self.effects_light.as_deref(),
                    feature_patches: self.feature_patches.as_deref(),
                    skin: None,
                    heal: HealRender::Export(&patches),
                },
                tile.orientation,
                &tag,
            )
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
        Ok(upload_export_tile(
            device,
            queue,
            roi,
            &rgba,
            "develop pre-n17 tile",
        ))
    }
}

fn upload_export_tile(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    roi: Roi,
    rgba: &[[f32; 4]],
    label: &str,
) -> wgpu::Texture {
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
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
        bytemuck::cast_slice(rgba),
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(roi.w * 16),
            rows_per_image: None,
        },
        tex.size(),
    );
    tex
}

fn exec_to_pyr(err: ExecError) -> PyrError {
    match err {
        ExecError::Cancelled => PyrError::Cancelled,
        ExecError::Oom => PyrError::OutOfMemory,
        ExecError::DeviceLost => PyrError::DeviceLost,
        ExecError::Other(msg) => PyrError::Render(msg),
    }
}

/// Maximum sharpen halo supported by `literaw-gpu`'s `sharpen.wgsl`.
const MAX_SHARPEN_RADIUS_PX: u32 = 16;

enum GpuSharpen {
    None,
    Stage(Uniform<2>),
    FallbackCpu,
}

fn gpu_tone_stage(p: &DevelopParams) -> Option<ToneStage> {
    let tone = ToneResolved::from_params(&p.tone, &TONE_CONSTS_V1);
    if tone.is_identity() {
        return None;
    }
    let k = &TONE_CONSTS_V1;
    let params = ToneParamsGpu {
        amps: [tone.a_h, tone.a_s, tone.a_w, tone.a_b],
        w_hs: [k.w_h.0, k.w_h.1, k.w_s.0, k.w_s.1],
        w_wb: [k.w_w.0, k.w_w.1, k.w_b.0, k.w_b.1],
        contrast: [tone.kappa, k.phi.0, k.phi.1, k.gain_clamp_log2],
        luma: [Y_REC2020[0], Y_REC2020[1], Y_REC2020[2], GREY],
        grid: [0.0; 4],
        roi: [0; 4],
    };
    let grid_radius = (tone.a_h != 0.0 || tone.a_s != 0.0).then_some(k.guided_r_rel);
    Some(ToneStage {
        params: bytemuck::cast(params),
        grid_radius,
    })
}

#[allow(clippy::cast_possible_truncation)] // f64 → f32 uniform
fn gpu_presence_stage(p: &DevelopParams, long_edge_l0: u32, level: u8) -> Option<PresenceStage> {
    let k = &PRESENCE_CONSTS_V1;
    let resolved = PresenceResolved::from_params(&p.presence, k);
    if resolved.is_identity() {
        return None;
    }
    let long_edge_px = f64::from(long_edge_l0) / 2.0_f64.powi(i32::from(level));
    let sigma1 = (k.tex_sigma1_rel * long_edge_px as f32).max(0.5);
    let params = PresenceParamsGpu {
        k: [
            resolved.k_tex,
            resolved.k_clar,
            resolved.dehaze,
            f32::from(resolved.skin_protect),
        ],
        tex: [
            sigma1,
            sigma1 * k.tex_ratio,
            k.tex_edge_tau,
            k.gain_clamp_log2,
        ],
        clar: [k.clar_mid_sigma, k.skin_protect_factor, 0.0, 0.0],
        haze: [1.0, k.haze_omega, k.haze_t0, k.haze_neg_veil],
        atmos: [0.0; 4],
        skin: [
            SKIN_BAND_V1.h_center_deg.to_radians(),
            SKIN_BAND_V1.h_core.to_radians(),
            SKIN_BAND_V1.h_edge.to_radians(),
            0.0,
        ],
        skin_c: [
            SKIN_BAND_V1.c_lo.0,
            SKIN_BAND_V1.c_lo.1,
            SKIN_BAND_V1.c_hi.0,
            SKIN_BAND_V1.c_hi.1,
        ],
        skin_l: [
            SKIN_BAND_V1.l_lo.0,
            SKIN_BAND_V1.l_lo.1,
            SKIN_BAND_V1.l_hi.0,
            SKIN_BAND_V1.l_hi.1,
        ],
        grid: [0.0; 4],
        roi: [0; 4],
    };
    let clarity =
        (resolved.k_clar != 0.0).then_some((f64::from(k.clar_r_rel) * long_edge_px, k.clar_eps));
    Some(PresenceStage {
        params: bytemuck::cast(params),
        clarity,
    })
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // 3*sigma >= 1.5 and <= 16
fn gpu_sharpen_uniform(p: &DevelopParams, level: u8) -> GpuSharpen {
    let int = |v: i16| u32::try_from(v).unwrap_or(0);
    let Some(s) = SharpenResolved::from_params(
        int(p.sharpen.amount),
        p.sharpen.radius,
        int(p.sharpen.detail),
        int(p.sharpen.mask),
        u32::from(level),
    ) else {
        return GpuSharpen::None;
    };
    let radius_px = (3.0 * s.sigma).ceil() as u32;
    if radius_px > MAX_SHARPEN_RADIUS_PX {
        return GpuSharpen::FallbackCpu;
    }
    let params = SharpenParamsGpu {
        sigma: s.sigma,
        k: s.k,
        tau: s.tau,
        mask_t: s.mask_t,
        mask_mu: s.mask_mu,
        radius_px,
        enabled: 1,
        _pad: 0,
    };
    GpuSharpen::Stage(bytemuck::cast(params))
}

#[allow(clippy::cast_possible_truncation)] // f64 → f32 uniform
fn gpu_hsl_bytes(p: &DevelopParams) -> Option<[u8; HSL_PARAMS_SIZE]> {
    let hsl = HslResolved::from_params(&p.hsl, p.vibrance, p.saturation);
    let has_vibsat = p.vibrance != 0 || p.saturation != 0;
    let has_bands = hsl.has_bands();
    if !has_vibsat && !has_bands {
        return None;
    }
    let split = |v: [f64; 8]| -> [[f32; 4]; 2] {
        std::array::from_fn(|i| std::array::from_fn(|j| v[i * 4 + j] as f32))
    };
    let b = BandCenters::compute();
    let hue = std::array::from_fn(|k| {
        let gap = if hsl.h[k] >= 0.0 {
            b.gap_pos[k]
        } else {
            b.gap_neg[k]
        };
        hsl.h[k] / 100.0 * HSL_CONSTS.hue_frac * gap
    });
    let params = HslParamsGpu {
        centers: split(b.c),
        gap_pos: split(b.gap_pos),
        gap_neg: split(b.gap_neg),
        hue: split(hue),
        sat: split(hsl.s.map(|v| v / 100.0)),
        lum: split(hsl.l.map(|v| HSL_CONSTS.lum_ev * v / 100.0)),
        consts: [
            HSL_CONSTS.gate_lo as f32,
            HSL_CONSTS.gate_hi as f32,
            f32::from(u8::from(has_bands)),
            f32::from(u8::from(has_vibsat)),
        ],
        vibsat: [
            (hsl.vibrance / 100.0) as f32,
            (hsl.saturation / 100.0) as f32,
            0.0,
            0.0,
        ],
    };
    Some(bytemuck::cast(params))
}

#[allow(clippy::cast_possible_truncation)] // f64 → f32 uniform
fn gpu_grading_bytes(p: &DevelopParams) -> Option<[u8; GRADING_PARAMS_SIZE]> {
    let r = GradingResolved::from_params(&p.grading);
    if r.is_identity() {
        return None;
    }
    let k = GRADING_CONSTS;
    let tint = r.tint.map(|t| t.map(|v| (k.kappa * v) as f32));
    let pivot = 0.5 - 0.25 * f64::from(p.grading.balance) / 100.0;
    let y_max = DRT_V1.y_max as f32;
    let params = GradingParamsGpu {
        tint_sm: [tint[0][0], tint[0][1], tint[1][0], tint[1][1]],
        tint_hg: [tint[2][0], tint[2][1], tint[3][0], tint[3][1]],
        lum: r.lum.map(|v| (k.lum_ev * v) as f32),
        masks: [
            (0.6 * pivot) as f32,
            (pivot + 0.4 * (1.0 - pivot)) as f32,
            (k.tau_min + k.tau_span * f64::from(p.grading.blending) / 100.0) as f32,
            1.0,
        ],
        lp: [y_max, drt_inverse([y_max; 3], &DRT_V1)[0], 0.0, 0.0],
        pad: [0.0; 4],
    };
    Some(bytemuck::cast(params))
}

#[allow(clippy::cast_possible_truncation)] // f64 → f32 uniform
fn warp_params_gpu(map: &GeomMap, filter: WarpFilter) -> Option<WarpParamsGpu> {
    let (w, h) = map.src_size;
    if w > 0xffff || h > 0xffff {
        return None;
    }
    let (sw, sh) = (f64::from(w), f64::from(h));
    let (wo, ho) = if map.orient.swaps_axes() {
        (sh, sw)
    } else {
        (sw, sh)
    };
    let (cx, cy) = (wo / 2.0, ho / 2.0);
    let mut inv = map.h_inv;
    for row in &mut inv {
        row[2] += row[0] * cx + row[1] * cy;
    }
    let last = inv[2];
    for (row, c) in inv.iter_mut().zip([cx, cy]) {
        for (a, b) in row.iter_mut().zip(last) {
            *a -= c * b;
        }
    }

    let vec4 = |v: [f64; 4]| v.map(|x| x as f32);
    let orient = map.orient.m.map(|row| row.map(f32::from));
    let crop = &map.crop;
    let (sin, cos) = crop.angle_deg.to_radians().sin_cos();
    let mut p: WarpParamsGpu = bytemuck::Zeroable::zeroed();
    p.crop_center = [
        ((crop.x + crop.w / 2.0) * wo) as f32,
        ((crop.y + crop.h / 2.0) * ho) as f32,
    ];
    p.crop_half = [(crop.w * cx) as f32, (crop.h * cy) as f32];
    p.out_size = [
        f64::from(map.out_size.0) as f32,
        f64::from(map.out_size.1) as f32,
    ];
    (p.cos_t, p.sin_t) = (cos as f32, sin as f32);
    p.h_inv = std::array::from_fn(|j| vec4([inv[0][j], inv[1][j], inv[2][j], 0.0]));
    p.orient_inv = [orient[0][0], orient[1][0], orient[0][1], orient[1][1]];
    p.o_center = [cx as f32, cy as f32];
    p.c_center = [(sw / 2.0) as f32, (sh / 2.0) as f32];
    (p.r_norm, p.s_auto) = (1.0, 1.0);
    if let Some(lens) = &map.lens {
        (p.r_norm, p.s_auto) = (lens.r_norm_px as f32, lens.s_auto as f32);
        p.dist_s = lens.s_dist as f32;
        (p.dist_model, p.dist_coef) = match lens.distortion {
            DistortionModel::None => (0, [0.0; 4]),
            DistortionModel::Ptlens { a, b, c } => (1, vec4([a, b, c, 0.0])),
            DistortionModel::Poly3 { k1 } => (2, vec4([k1, 0.0, 0.0, 0.0])),
            DistortionModel::Poly5 { k1, k2 } => (3, vec4([k1, k2, 0.0, 0.0])),
        };
        (p.tca_model, p.tca_r, p.tca_b) = match lens.tca {
            TcaModel::None => (0, [0.0; 4], [0.0; 4]),
            TcaModel::Linear { k_r, k_b } => {
                (1, vec4([k_r, 0.0, 0.0, 0.0]), vec4([k_b, 0.0, 0.0, 0.0]))
            }
            TcaModel::Poly3 { r, b } => (
                2,
                vec4([r[0], r[1], r[2], 0.0]),
                vec4([b[0], b[1], b[2], 0.0]),
            ),
        };
    }
    p.filter_mode = u32::from(filter == WarpFilter::Lanczos3);
    p.support = GeomConsts::LANCZOS_MAX_RADIUS_PX;
    p.src_w_h = w | (h << 16);
    Some(p)
}

#[cfg(test)]
mod feature_tests {
    use super::*;
    use crate::analysis::mask_refine::{
        Affine2, Capability, FaceId, MaskClass, MaskPlane, MaskSet, MaskSource,
    };
    use crate::graph::{AdapterClass, CacheBudget, MemoryNodeCache};
    use crate::mask::{
        coord::{CoordMap, RenderRegion},
        stroke::GuideSource,
    };
    use crate::params::mask::MaskError;
    use literaw_ai::parsing::FaceMasks;
    use literaw_color::measure::{Mt0, delta_e_2000};
    use serde_json::json;

    struct Grid;
    impl CoordMap for Grid {
        fn s_to_o(&self, level: u8, px: [f32; 2]) -> [f32; 2] {
            let scale = 2f32.powi(i32::from(level));
            [px[0] * scale / 64.0, px[1] * scale / 32.0]
        }

        fn o_pixel_size(&self) -> [u32; 2] {
            [64, 32]
        }
    }
    impl GuideSource for Grid {
        fn oklab(&self, region: RenderRegion) -> Result<Vec<[f32; 3]>, MaskError> {
            Ok(vec![[0.65, 0.03, 0.02]; (region.w * region.h) as usize])
        }
    }

    // TC-INT-PIPE-010, REQ-P08-30: optional A04 skin weights follow the same
    // image and generation as the colour stack; an empty plane suppresses protection.
    #[test]
    #[allow(clippy::unwrap_used)]
    fn n13_skin_plane_participates_in_pixels_and_cache_key() {
        let cache = Arc::new(MemoryNodeCache::new(CacheBudget {
            gpu_bytes: 0,
            cpu_bytes: 8 << 20,
        }));
        let make = |alpha: u8| {
            let skin = MaskPlane::new(
                64,
                32,
                Affine2 {
                    m: [[1.0 / 64.0, 0.0, 0.0], [0.0, 1.0 / 32.0, 0.0]],
                },
                vec![alpha; 64 * 32].into(),
                1.0,
                MaskSource::Polygon,
            );
            DevelopExecutor::new(
                DevelopConfig {
                    color: SourceColor::WorkingRgb,
                    long_edge_l0: 64,
                    cfa: None,
                    noise_model: None,
                    lut_loader: None,
                },
                Arc::clone(&cache) as _,
            )
            .unwrap()
            .with_feature_analysis(FeatureAnalysis {
                key: [alpha; 32],
                source_size_l0: [64, 32],
                coords: Arc::new(Grid),
                guide: Arc::new(Grid),
                masks: Arc::new(MaskSet {
                    capability: Capability::Reduced,
                    faceset_hash: [0; 32],
                    mask_w: 64,
                    mask_h: 32,
                    global: [(MaskClass::FaceSkin, skin)].into(),
                    faces: Vec::new(),
                    face_owner: None,
                    models: Vec::new(),
                    impl_version: 1,
                }),
                faces: Vec::new(),
            })
        };
        let image = LinearImage {
            w: 64,
            h: 32,
            data: vec![[0.35, 0.20, 0.13, 1.0]; 64 * 32],
        };
        let mut p = DevelopParams::default();
        p.sharpen.amount = 0;
        p.denoise.chroma = 0;
        p.grading.global.l = 50;
        p.look.skin_protect_scope = SkinProtectScope::ColorStack;
        p.look.skin_protect = 100;
        let req = PreviewRequest {
            params: &p,
            map: &GeomMap::of_image(
                &p.geometry,
                &crate::compare::SourceFrame {
                    size: (64, 32),
                    exif: 1,
                    focal_35mm: None,
                },
                None,
            ),
            ctx: &RenderCtx {
                source_fast_hash: "n13-skin-plane".into(),
                decoder_version: "test".into(),
                working_space: "rec2020_linear",
                display_profile: None,
                adapter: AdapterClass::Cpu,
            },
            session: "n13-skin-plane",
            level: 0,
            quality: Quality::Settled,
            pyramid_gen: 0,
            output: None,
            cancel: &CancellationToken::new(),
        };
        let protected = make(255).render_linear(&image, &req).unwrap().rgba8;
        let empty = make(0).render_linear(&image, &req).unwrap().rgba8;
        assert_ne!(protected, empty);
        let mut unprotected = p.clone();
        unprotected.look.skin_protect = 0;
        let req = PreviewRequest {
            params: &unprotected,
            ..req
        };
        assert_eq!(empty, make(255).render_linear(&image, &req).unwrap().rgba8);
    }

    // TC-UNIT-MASK-002: a preview map resolved for its level places masks like the L0 map.
    #[test]
    #[allow(clippy::unwrap_used)]
    fn level_map_keeps_lens_distortion_at_l0() {
        use crate::optics::{LensResolved, interp::s_auto, models::radius_norm};
        let map = |size: (u32, u32)| {
            let (w, h) = (f64::from(size.0), f64::from(size.1));
            let (r_norm_px, r_norm_vig_px) = radius_norm(w, h, 1.5, 1.5, 1.5);
            let distortion = DistortionModel::Poly3 { k1: -0.04 };
            let source = crate::compare::SourceFrame {
                size,
                exif: 6,
                focal_35mm: None,
            };
            let lens = LensResolved {
                s_auto: s_auto(&distortion, 1.0, w, h, r_norm_px),
                distortion,
                tca: TcaModel::None,
                vignette: None,
                r_norm_px,
                r_norm_vig_px,
                s_dist: 1.0,
                v_vig: 0.0,
            };
            GeomMap::of_image(&DevelopParams::default().geometry, &source, Some(lens))
        };
        let l0 = map((1600, 1120));
        let from_level = geom_at_l0(&map((400, 280)), l0.src_size);
        for px in [[80.0, 60.0], [800.0, 560.0], [1500.0, 200.0]] {
            let a = l0.source_to_oriented(px).unwrap();
            let b = from_level.source_to_oriented(px).unwrap();
            assert!((a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9, "{a:?} {b:?}");
        }
    }

    fn face_planes(id: FaceId, x: u8) -> FaceMasks {
        let data: Arc<[u8]> = (0..128)
            .map(|i| {
                if (2..14).contains(&(i % 16)) && (1..7).contains(&(i / 16)) {
                    255
                } else {
                    0
                }
            })
            .collect();
        let affine = Affine2 {
            m: [
                [1.0 / 64.0, 0.0, f32::from(x) / 64.0],
                [0.0, 1.0 / 32.0, 0.25],
            ],
        };
        FaceMasks {
            face_id: id,
            planes: [(
                MaskClass::EyeL,
                MaskPlane::new(16, 8, affine, data, 1.0, MaskSource::Polygon),
            )]
            .into(),
        }
    }

    // TC-UNIT-LIQ-011 / TC-INT-LIQ-005 — N15 uses the same prepared warp and halo in
    // settled preview and export. A prepared warp for an older retouch edit cannot be reused.
    #[test]
    #[allow(
        clippy::unwrap_used,
        clippy::cast_precision_loss,
        clippy::too_many_lines
    )]
    fn n15_liquify_warp_participates_in_the_shared_chain() {
        use crate::nodes::retouch::liquify::LiquifyWarp;
        use literaw_retouch::liquify::ManualGrid;

        let full = Roi {
            x: 0,
            y: 0,
            w: 64,
            h: 32,
        };
        let image = LinearImage {
            w: full.w,
            h: full.h,
            data: (0..full.w * full.h)
                .map(|i| [0.2 + (i % full.w) as f32 / 128.0, 0.2, 0.2, 1.0])
                .collect(),
        };
        let mut manual = ManualGrid::for_image(full.w, full.h).unwrap();
        manual.u.fill([2.0 / 64.0, 0.0]);
        let mut neutral = DevelopParams::default();
        neutral.sharpen.amount = 0;
        neutral.denoise.chroma = 0;
        let mut p = neutral.clone();
        p.retouch.layers.push(json!({
            "id": "manual", "type": "liquify_manual",
            "params": manual.encode().unwrap().params,
        }));
        let exec = DevelopExecutor::new(
            DevelopConfig {
                color: SourceColor::WorkingRgb,
                long_edge_l0: full.w,
                cfa: None,
                noise_model: None,
                lut_loader: None,
            },
            Arc::new(MemoryNodeCache::new(CacheBudget {
                gpu_bytes: 0,
                cpu_bytes: 8 << 20,
            })),
        )
        .unwrap()
        .with_liquify_warp(
            &p,
            LiquifyWarp::new(&[], Some(&manual), [full.w, full.h]).unwrap(),
        );
        let ctx = RenderCtx {
            source_fast_hash: "r05-test".into(),
            decoder_version: "test".into(),
            working_space: "rec2020_linear",
            display_profile: None,
            adapter: AdapterClass::Cpu,
        };
        let render = |params, roi, quality| {
            let seed_rgba: Arc<[f32]> = slice_linear_roi(&image, roi).unwrap().into();
            let (_, entry) = exec
                .run_pre_n17(&PreN17Args {
                    params,
                    ctx: &ctx,
                    session: "r05",
                    roi,
                    full_size: (full.w, full.h),
                    level: 0,
                    quality,
                    cancel: &CancellationToken::new(),
                    seed_key: seed_cache_key(&ctx, 0, roi, 0, b"r05", seed_rgba.len()),
                    seed_rgba,
                    skip_n04n: false,
                    tone_grid: None,
                    presence_prep: None,
                    look: None,
                    local: None,
                    effects: None,
                    effects_light: None,
                    feature_patches: None,
                    skin: None,
                    heal: HealRender::Skip,
                })
                .unwrap();
            let CachePayload::Cpu(out) = &entry.payload else {
                panic!("missing N15 RGB")
            };
            Arc::clone(out)
        };
        let settled = render(&p, full, Quality::Settled);
        let unchanged = render(&neutral, full, Quality::Settled);
        assert!(settled[32 * 3] > unchanged[32 * 3]);
        let halo = exec.pre_n17_halo(&p);
        assert_eq!(halo - exec.pre_n17_halo(&neutral), 5);
        let roi = expand_and_clamp(
            Roi {
                x: 32,
                w: 32,
                ..full
            },
            halo,
            full.w,
            full.h,
        );
        let tiled = render(&p, roi, Quality::Export);
        for (full_row, tile) in settled
            .chunks_exact(64 * 3)
            .zip(tiled.chunks_exact(roi.w as usize * 3))
        {
            assert_eq!(&full_row[32 * 3..], &tile[(32 - roi.x) as usize * 3..]);
        }
    }

    // TC-INT-FEAT-001
    #[test]
    #[allow(clippy::unwrap_used, clippy::too_many_lines)]
    fn n15_face_ref_and_common_roi_cross_a_tile_edge() {
        let exec = DevelopExecutor::new(
            DevelopConfig {
                color: SourceColor::WorkingRgb,
                long_edge_l0: 64,
                cfa: None,
                noise_model: None,
                lut_loader: None,
            },
            Arc::new(MemoryNodeCache::new(CacheBudget {
                gpu_bytes: 0,
                cpu_bytes: 8 << 20,
            })),
        )
        .unwrap()
        .with_feature_analysis(FeatureAnalysis {
            key: [4; 32],
            source_size_l0: [64, 32],
            coords: Arc::new(Grid),
            guide: Arc::new(Grid),
            masks: Arc::new(MaskSet {
                capability: Capability::Reduced,
                faceset_hash: [0; 32],
                mask_w: 64,
                mask_h: 32,
                global: std::collections::BTreeMap::new(),
                faces: vec![face_planes(FaceId(1), 5), face_planes(FaceId(2), 37)],
                face_owner: None,
                models: Vec::new(),
                impl_version: 1,
            }),
            faces: [(FaceId(1), 5), (FaceId(2), 37)]
                .map(|(id, x)| FeatureFace {
                    id,
                    source_roi: Roi {
                        x,
                        y: 8,
                        w: 16,
                        h: 8,
                    },
                    iod_px: 20.0,
                    irises: Vec::new(),
                    lips_outer: Vec::new(),
                })
                .to_vec(),
        });
        let executor = Arc::new(exec);
        let ctx = RenderCtx {
            source_fast_hash: "r04-test".into(),
            decoder_version: "test".into(),
            working_space: "rec2020_linear",
            display_profile: None,
            adapter: AdapterClass::Cpu,
        };
        let mut p = DevelopParams::default();
        // These tiles carry no halo, so upstream sharpening must be off to measure R04 alone.
        p.sharpen.amount = 0;
        p.denoise.chroma = 0;
        let neutral = p.clone();
        p.retouch.layers.push(json!({
            "id": "r1", "type": "eye_enhance", "opacity": 75,
            "face_ref": {"faceId": "0000000000000002", "bboxNorm": [0.58, 0.25, 0.25, 0.25]},
            "params": {"brighten": 45, "vessel": 0, "detail": 30}
        }));
        let image = Arc::new(LinearImage {
            w: 64,
            h: 32,
            data: (0..2048)
                .map(|i| {
                    let rgb = if i % 11 == 0 {
                        [0.24, 0.22, 0.23]
                    } else {
                        [0.28, 0.26, 0.26]
                    };
                    [rgb[0], rgb[1], rgb[2], 1.0]
                })
                .collect(),
        });
        let cancel = CancellationToken::new();
        let full = Roi {
            x: 0,
            y: 0,
            w: 64,
            h: 32,
        };
        let render = |params, roi: Roi, patches| {
            let seed_rgba: Arc<[f32]> = slice_linear_roi(&image, roi).unwrap().into();
            let (_, entry) = executor
                .run_pre_n17(&PreN17Args {
                    params,
                    ctx: &ctx,
                    session: "r04",
                    roi,
                    full_size: (64, 32),
                    level: 0,
                    quality: Quality::Export,
                    cancel: &cancel,
                    seed_key: seed_cache_key(&ctx, 0, roi, 0, b"test", seed_rgba.len()),
                    seed_rgba,
                    skip_n04n: false,
                    tone_grid: None,
                    presence_prep: None,
                    look: None,
                    local: None,
                    effects: None,
                    effects_light: None,
                    feature_patches: patches,
                    skin: None,
                    heal: HealRender::Skip,
                })
                .unwrap();
            let CachePayload::Cpu(out) = &entry.payload else {
                panic!("missing N15 RGB");
            };
            Arc::clone(out)
        };
        let before = render(&neutral, full, None);
        let after = render(&p, full, None);
        let mut export = executor.tile_source(
            ExportSource::Linear(image.clone()),
            p.clone(),
            ctx.clone(),
            "r04",
            0,
            false,
            cancel.clone(),
        );
        export
            .ensure_feature_patches(Orientation::from_exif(1))
            .unwrap();
        let patches = export.feature_patches.as_ref().unwrap();
        let mt0 = Mt0::new().unwrap();
        let de = |a: &[f32], b: &[f32]| {
            delta_e_2000(mt0.mt1([a[0], a[1], a[2]]), mt0.mt1([b[0], b[1], b[2]]))
        };
        let mut max_error = 0.0_f64;
        let mut changed = [0; 2];
        for (tile, x, w) in [(0, 0, 45), (1, 45, 19)] {
            let rgb = render(&p, Roi { x, y: 0, w, h: 32 }, Some(patches));
            for (index, px) in rgb.chunks_exact(3).enumerate() {
                let i = (index / w as usize) * 64 + index % w as usize + x as usize;
                max_error = max_error.max(de(px, &after[3 * i..][..3]));
                if de(px, &before[3 * i..][..3]) > 0.01 {
                    assert!(
                        (34..56).contains(&(i % 64)),
                        "unselected face or background changed"
                    );
                    changed[tile] += 1;
                }
            }
        }
        eprintln!("R04 tile/full ΔE00 max={max_error:.6}; changed pixels per tile={changed:?}");
        assert!(changed.into_iter().all(|n| n > 0));
        assert!(max_error <= 0.1);
    }
}
