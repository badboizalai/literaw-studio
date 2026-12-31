//! N14 applies adjustments to the running image, with alpha prepared from the original N14 input.

use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use literaw_color::cat::bradford_xy;
use literaw_color::cct::{cct_duv_from_xy, xy_from_cct_duv};
use literaw_color::curvespace::{perceptual_luma, perceptual_luma_inv};
use literaw_color::drt::DRT_V1;
use literaw_color::oklab::OklabWork;
use literaw_color::primaries::{D65_XY, REC2020, mat_mul};
use tokio_util::sync::CancellationToken;

use super::denoise::{DenoiseConsts, DenoiseResolved, NoiseModel};
use super::presence::{
    HazeStats, PRESENCE_CONSTS_V1, PresenceResolved, SKIN_BAND_V1, VIBSAT_CONSTS_V1, texture,
};
use super::sharpen::SharpenResolved;
use super::tone::{
    GREY, TONE_CONSTS_V1, ToneParamsGpu, ToneResolved, Y_REC2020, apply_gain, log_lum,
};
use super::wb::TINT_TO_DUV;
use crate::geom::GeomMap;
use crate::graph::{
    CacheEntry, CachePayload, ExecError, NodeExec, NodeId, NodeInput, Quality, Roi,
};
use crate::mask::feather::FeatherPlan;
use crate::mask::refine::JointBilateral;
use crate::ops::{pyramid::Plane, vibsat};
use crate::params::mask::{LocalAdjust, MAX_MASKS, Mask};
use crate::params::{Denoise, DevelopParams, Presence, Tone};
use crate::tiles::{ExportTile, OpSourceRegion, TilePlan, plan_export_tiles};

const INTERACTIVE_HEAVY_LIMIT: usize = 4;

#[derive(Debug, thiserror::Error)]
pub enum LocalError {
    #[error("N14 accepts at most {MAX_MASKS} masks, got {0}")]
    MaskCount(usize),
    #[error("N14 image does not match the ROI")]
    ImageSize,
    #[error("N14 alpha plane {0} does not match the ROI")]
    AlphaSize(usize),
    #[error("N14 dehaze needs the shared L3 airlight and veil")]
    Haze,
    #[error("N14 denoise needs a working-RGB noise model")]
    Noise,
    #[error(transparent)]
    Color(#[from] literaw_color::ColorError),
    #[error("N14 cancelled")]
    Cancelled,
}

/// Image-wide preparation supplied by the caller (DEC-045). The veil is sampled from the
/// P05 luminance-percentile field at the current ROI and level. The noise model is calibrated
/// in working RGB, with unit white balance for the already white-balanced image.
#[derive(Clone, Copy, Default)]
pub struct LocalSources<'a> {
    pub haze: Option<(HazeStats, &'a [f32])>,
    pub noise: Option<&'a NoiseModel>,
}

/// Storage layout shared with n14_local.wgsl. The white-balance matrix is stored in rows.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct LocalPointwise {
    tone: ToneParamsGpu,
    wb: [[f32; 4]; 3],
    color: [f32; 4],    // saturation, tint a/L, tint b/L, unused
    controls: [f32; 4], // exposure gain, tone enabled, WB enabled, unused
}

/// Shader parameters and alpha plane of one mask.
pub type GpuLayer<'a> = (LocalPointwise, &'a [f32]);

struct Stage {
    index: usize,
    pointwise: LocalPointwise,
    tone: ToneResolved,
    saturation: i16,
    presence: PresenceResolved,
    sharpen: Option<SharpenResolved>,
    noise: u8,
}

impl Stage {
    fn has_neighborhood(&self) -> bool {
        self.presence.k_clar != 0.0
            || self.presence.k_tex != 0.0
            || self.sharpen.is_some()
            || self.noise != 0
    }
}

pub struct LocalPlan {
    stages: Vec<Stage>,
    long_edge: f64,
    level: u8,
    halo: u32,
}

impl LocalPlan {
    /// Resolve validated M01 masks for the current level/quality. Edge lengths are at L0
    /// in the render grid and the mask's O grid, respectively.
    ///
    /// # Errors
    /// More than 32 masks, or a failed white-balance transform.
    pub fn new(
        masks: &[Mask],
        long_edge_l0: u32,
        o_long_l0: u32,
        level: u8,
        quality: Quality,
    ) -> Result<Self, LocalError> {
        if masks.len() > MAX_MASKS {
            return Err(LocalError::MaskCount(masks.len()));
        }
        let long_edge = f64::from(long_edge_l0) / 2.0_f64.powi(i32::from(level));
        let mut plan = Self {
            stages: Vec::new(),
            long_edge,
            level,
            halo: 0,
        };
        let mut heavy_count = 0;
        for (index, mask) in masks.iter().enumerate() {
            if !mask.enabled || mask.opacity == 0 {
                continue;
            }
            let mut adjust = mask.adjust.clone();
            if adjust.color.is_some_and(|color| color.s == 0.0) {
                adjust.color = None;
            }
            if is_heavy(&adjust) {
                heavy_count += 1;
                if quality == Quality::Interactive && heavy_count > INTERACTIVE_HEAVY_LIMIT {
                    adjust.texture = 0;
                    adjust.clarity = 0;
                    adjust.dehaze = 0;
                    adjust.sharpness = 0;
                    adjust.noise = 0;
                }
            }
            let sharpen =
                SharpenResolved::from_params(u32::from(adjust.sharpness), 1.0, 25, 0, level.into());
            if sharpen.is_none() {
                adjust.sharpness = 0;
            }
            if adjust == LocalAdjust::default() {
                continue;
            }
            let (pointwise, tone) = pointwise(&adjust)?;
            let presence = PresenceResolved::from_params(
                &Presence {
                    texture: adjust.texture,
                    clarity: adjust.clarity,
                    dehaze: adjust.dehaze,
                    skin_protect: false,
                },
                &PRESENCE_CONSTS_V1,
            );
            let stage = Stage {
                index,
                pointwise,
                tone,
                saturation: adjust.saturation,
                presence,
                sharpen,
                noise: adjust.noise,
            };

            // RGB_i reads RGB_{i-1} through the current kernel, and alpha_i has an
            // independent path from the original N14 input. Later masks extend both paths.
            let feather = FeatherPlan::for_render(mask.feather, o_long_l0, level);
            let alpha_halo = if feather.level > level {
                0 // whole-image feather pass, including the refinements preceding it
            } else {
                feather.halo() + JointBilateral::at_level(o_long_l0, level).halo(mask.refine.smooth)
            };
            plan.halo = plan
                .halo
                .saturating_add(kernel_halo(&stage, long_edge, level))
                .max(alpha_halo);
            plan.stages.push(stage);
        }
        Ok(plan)
    }

    /// Indices in the mask list of the masks that change the image.
    pub(crate) fn active(&self) -> impl Iterator<Item = usize> + '_ {
        self.stages.iter().map(|stage| stage.index)
    }

    /// Longest N14 source dependency in pixels at the resolved level, before P11 alignment.
    #[must_use]
    pub fn halo_px(&self) -> u32 {
        self.halo
    }

    /// Ordered shader uniforms and final alpha planes. A stack containing a heavy operation
    /// uses the CPU reference for the entire stack pending T-M01-15.
    ///
    /// # Errors
    /// An active mask has no alpha plane.
    pub fn gpu_layers<'a>(
        &self,
        alpha: &[&'a [f32]],
    ) -> Result<Option<Vec<GpuLayer<'a>>>, LocalError> {
        if self
            .stages
            .iter()
            .any(|stage| stage.has_neighborhood() || stage.presence.dehaze != 0.0)
        {
            return Ok(None);
        }
        self.stages
            .iter()
            .map(|stage| {
                let plane = alpha
                    .get(stage.index)
                    .ok_or(LocalError::AlphaSize(stage.index))?;
                Ok((stage.pointwise, *plane))
            })
            .collect::<Result<_, _>>()
            .map(Some)
    }

    /// Render the entire padded ROI. Only the core of a tile is valid after cropping the halo.
    /// Alpha planes are indexed by the original mask list and already include opacity/refine.
    ///
    /// # Errors
    /// A required plane is missing or mismatched, or rendering was cancelled.
    pub fn render_cpu(
        &self,
        src: &[[f32; 3]],
        [width, height]: [u32; 2],
        alpha: &[&[f32]],
        sources: LocalSources<'_>,
        cancel: &CancellationToken,
    ) -> Result<Vec<[f32; 3]>, LocalError> {
        if (width as usize).checked_mul(height as usize) != Some(src.len()) {
            return Err(LocalError::ImageSize);
        }
        let work = OklabWork::new()?;
        let mut out = src.to_vec();
        let mut filtered = Vec::new();
        for stage in &self.stages {
            if cancel.is_cancelled() {
                return Err(LocalError::Cancelled);
            }
            let Some(&plane) = alpha
                .get(stage.index)
                .filter(|plane| plane.len() == src.len())
            else {
                return Err(LocalError::AlphaSize(stage.index));
            };
            if !plane.iter().any(|a| *a > 0.0) {
                continue;
            }
            if !stage.has_neighborhood() && stage.presence.dehaze == 0.0 {
                for (rgb, &alpha) in out.iter_mut().zip(plane) {
                    if alpha > 0.0 {
                        blend(rgb, apply_pointwise(stage, &work, *rgb), alpha);
                    }
                }
                continue;
            }
            filtered.clone_from(&out);
            for rgb in &mut filtered {
                *rgb = apply_pointwise(stage, &work, *rgb);
            }
            if stage.presence.dehaze != 0.0 {
                dehaze(&mut filtered, stage.presence.dehaze, sources)?;
            }
            presence(
                &mut filtered,
                width as usize,
                height as usize,
                self.long_edge,
                stage.presence,
            );
            if stage.noise != 0 {
                let model = sources.noise.ok_or(LocalError::Noise)?;
                DenoiseResolved::from_params(
                    &Denoise {
                        luma: stage.noise.into(),
                        chroma: 0,
                        ..Denoise::default()
                    },
                    self.level.into(),
                    model.clone(),
                    None,
                )
                .apply_cpu(&mut filtered, width, height);
            }
            if let Some(sharpen) = stage.sharpen {
                sharpen.apply_cpu_with(
                    &mut filtered,
                    width as usize,
                    height as usize,
                    |rgb| perceptual_luma(&DRT_V1, rgb),
                    |luma| perceptual_luma_inv(&DRT_V1, luma),
                );
            }
            for ((rgb, &next), &alpha) in out.iter_mut().zip(&filtered).zip(plane) {
                if alpha > 0.0 {
                    blend(rgb, next, alpha);
                }
            }
        }
        if cancel.is_cancelled() {
            return Err(LocalError::Cancelled);
        }
        Ok(out)
    }
}

fn is_heavy(a: &LocalAdjust) -> bool {
    a.texture != 0 || a.clarity != 0 || a.dehaze != 0 || a.sharpness != 0 || a.noise != 0
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // positive pixel radii rounded up
fn kernel_halo(stage: &Stage, long_edge: f64, level: u8) -> u32 {
    let k = &PRESENCE_CONSTS_V1;
    let mut halo = 0;
    if stage.presence.k_clar != 0.0 {
        halo += (3.0 * clarity_sigma(long_edge)).ceil() as u32;
    }
    if stage.presence.k_tex != 0.0 {
        let narrow = (f64::from(k.tex_sigma1_rel) * long_edge).max(0.5);
        halo += (3.0 * narrow * f64::from(k.tex_ratio)).ceil() as u32;
    }
    if let Some(sharpen) = stage.sharpen {
        halo += (3.0 * sharpen.sigma).ceil() as u32;
    }
    if stage.noise != 0 {
        let scales = DenoiseConsts::SCALES_C
            .saturating_sub(usize::from(level))
            .max(2);
        halo += 2 * ((1 << scales) - 1);
    }
    halo
}

fn clarity_sigma(long_edge: f64) -> f64 {
    // P05's default Gaussian base, including its f32 radius conversion.
    #[allow(clippy::cast_possible_truncation)]
    let radius = (f64::from(PRESENCE_CONSTS_V1.clar_r_rel) * long_edge) as f32;
    f64::from(radius) / 2.0
}

fn presence(rgb: &mut [[f32; 3]], w: usize, h: usize, long_edge: f64, p: PresenceResolved) {
    if p.k_clar == 0.0 && p.k_tex == 0.0 {
        return;
    }
    let k = &PRESENCE_CONSTS_V1;
    let mut luma = Plane {
        w,
        h,
        data: rgb.iter().copied().map(log_lum).collect(),
    };
    if p.k_clar != 0.0 {
        let base = texture::gaussian(&luma, clarity_sigma(long_edge));
        for (luma, base) in luma.data.iter_mut().zip(base.data) {
            let midtone = (-0.5 * (base / k.clar_mid_sigma).powi(2)).exp();
            *luma += p.k_clar * midtone * (*luma - base);
        }
    }
    if p.k_tex != 0.0 {
        texture::apply(&mut luma, long_edge, |_| p.k_tex, k);
    }
    for (rgb, adjusted) in rgb.iter_mut().zip(luma.data) {
        let delta = (adjusted - log_lum(*rgb)).clamp(-k.gain_clamp_log2, k.gain_clamp_log2);
        *rgb = apply_gain(*rgb, delta.exp2());
    }
}

fn dehaze(rgb: &mut [[f32; 3]], amount: f32, sources: LocalSources<'_>) -> Result<(), LocalError> {
    let Some((stats, veil)) = sources.haze else {
        return Err(LocalError::Haze);
    };
    if !stats.norm_s.is_finite()
        || stats.norm_s <= 0.0
        || !stats.atmos.iter().all(|a| a.is_finite())
        || (amount > 0.0 && veil.len() != rgb.len())
    {
        return Err(LocalError::Haze);
    }
    let k = &PRESENCE_CONSTS_V1;
    for (i, rgb) in rgb.iter_mut().enumerate() {
        let transmission = if amount > 0.0 {
            (1.0 - k.haze_omega * amount * veil[i].clamp(0.0, 1.0)).max(k.haze_t0)
        } else {
            1.0 + k.haze_neg_veil * amount
        };
        for (v, airlight) in rgb.iter_mut().zip(stats.atmos) {
            let intensity = v.max(0.0) / stats.norm_s;
            let adjusted = if amount > 0.0 {
                ((intensity - airlight) / transmission + airlight).max(intensity / 16.0)
            } else {
                transmission * intensity + (1.0 - transmission) * airlight
            };
            *v = adjusted * stats.norm_s;
        }
    }
    Ok(())
}

#[allow(clippy::cast_possible_truncation)] // f32 working-RGB matrix
fn pointwise(a: &LocalAdjust) -> Result<(LocalPointwise, ToneResolved), LocalError> {
    let k = &TONE_CONSTS_V1;
    let tone = ToneResolved::from_params(
        &Tone {
            contrast: a.contrast,
            highlights: a.highlights,
            shadows: a.shadows,
            whites: a.whites,
            blacks: a.blacks,
            ..Tone::default()
        },
        k,
    );
    let has_wb = a.temp != 0 || a.tint != 0;
    let mut wb = [[0.0; 4]; 3];
    if has_wb {
        let (d65_kelvin, d65_duv) = cct_duv_from_xy(D65_XY);
        // Relative WB in working Rec.2020. +100 temperature warms by 50 mired.
        let mired = 1e6 / d65_kelvin + f64::from(a.temp) * 0.5;
        let white = xy_from_cct_duv(1e6 / mired, d65_duv + f64::from(a.tint) * TINT_TO_DUV);
        let xyz = bradford_xy(D65_XY, white)?;
        let rgb = mat_mul(
            &REC2020.xyz_to_rgb()?,
            &mat_mul(&xyz, &REC2020.rgb_to_xyz()?),
        );
        wb = rgb.map(|[r, g, b]| [r as f32, g as f32, b as f32, 0.0]);
    }
    let mut color = [f32::from(a.saturation) / 100.0, 0.0, 0.0, 0.0];
    if let Some(tint) = a.color {
        // P07-style additive chroma proportional to lightness.
        let (sin, cos) = tint.h.to_radians().sin_cos();
        color[1] = 0.1 * tint.s * cos;
        color[2] = 0.1 * tint.s * sin;
    }
    Ok((
        LocalPointwise {
            tone: ToneParamsGpu {
                amps: [tone.a_h, tone.a_s, tone.a_w, tone.a_b],
                w_hs: [k.w_h.0, k.w_h.1, k.w_s.0, k.w_s.1],
                w_wb: [k.w_w.0, k.w_w.1, k.w_b.0, k.w_b.1],
                contrast: [tone.kappa, k.phi.0, k.phi.1, k.gain_clamp_log2],
                luma: [Y_REC2020[0], Y_REC2020[1], Y_REC2020[2], GREY],
                grid: [0.0; 4],
                roi: [0; 4],
            },
            wb,
            color,
            controls: [
                a.exposure.exp2(),
                f32::from(u8::from(!tone.is_identity())),
                f32::from(u8::from(has_wb)),
                0.0,
            ],
        },
        tone,
    ))
}

#[allow(clippy::cast_possible_truncation)] // Oklab returns f64; image is f32
fn apply_pointwise(stage: &Stage, work: &OklabWork, mut rgb: [f32; 3]) -> [f32; 3] {
    let params = &stage.pointwise;
    if params.controls[2] != 0.0 {
        rgb = params
            .wb
            .map(|[r, g, b, _]| r * rgb[0] + g * rgb[1] + b * rgb[2]);
    }
    rgb = apply_gain(rgb, params.controls[0]);
    rgb = stage.tone.apply_rgb(rgb, log_lum(rgb), &TONE_CONSTS_V1);
    rgb = vibsat::apply(
        work,
        rgb,
        0,
        stage.saturation,
        &VIBSAT_CONSTS_V1,
        &SKIN_BAND_V1,
    );
    let [_, tint_a, tint_b, _] = params.color;
    if tint_a != 0.0 || tint_b != 0.0 {
        let [l, a, b] = work.from_work(rgb.map(f64::from));
        rgb = work
            .to_work([l, a + l * f64::from(tint_a), b + l * f64::from(tint_b)])
            .map(|v| v as f32);
    }
    rgb
}

fn blend(rgb: &mut [f32; 3], changed: [f32; 3], alpha: f32) {
    for (old, new) in rgb.iter_mut().zip(changed) {
        *old += alpha.min(1.0) * (new - *old);
    }
}

/// Prepared alpha planes in mask-list order and image-shared adjustments for the requested ROI.
#[derive(Default)]
pub struct LocalInputs {
    pub alpha: Vec<Vec<f32>>,
    pub haze: Option<(HazeStats, Vec<f32>)>,
    pub noise: Option<NoiseModel>,
}

/// P02 CPU executor. The source evaluates masks on the unmodified Rec.2020 N14 input.
/// Its data must correspond to the source and mask revision of the current render.
pub struct LocalNode<F> {
    pub long_edge_l0: u32,
    pub o_long_l0: u32,
    pub prepare: F,
}

impl<F> LocalNode<F> {
    /// Feed the composed L0 N14 halo into P11 before its 16 px alignment.
    ///
    /// # Errors
    /// The document's masks cannot be decoded or resolved.
    pub fn plan_export(
        &self,
        params: &DevelopParams,
        map: &GeomMap,
        tile_size: u32,
        post_n17_halo: u32,
        upstream_halo: u32,
        heal_ops: &[OpSourceRegion],
    ) -> Result<(TilePlan, Vec<ExportTile>), ExecError> {
        let masks = decode_masks(params)?;
        let plan = LocalPlan::new(
            &masks,
            self.long_edge_l0,
            self.o_long_l0,
            0,
            Quality::Export,
        )
        .map_err(exec_error)?;
        Ok(plan_export_tiles(
            map,
            tile_size,
            post_n17_halo,
            upstream_halo.saturating_add(plan.halo_px()),
            heal_ops,
        ))
    }
}

impl<F> NodeExec for LocalNode<F>
where
    F: Fn(&[Mask], &[[f32; 3]], Roi, u8) -> Result<LocalInputs, ExecError> + Send + Sync,
{
    fn id(&self) -> NodeId {
        NodeId("N14")
    }

    fn run_cpu(&self, p: &DevelopParams, input: NodeInput<'_>) -> Result<CacheEntry, ExecError> {
        if input.cancel.is_cancelled() {
            return Err(ExecError::Cancelled);
        }
        let Some(CachePayload::Cpu(src)) = input.inputs.first().map(|entry| &entry.payload) else {
            return Err(ExecError::Other("N14 needs linear RGB input".into()));
        };
        let masks = decode_masks(p)?;
        let plan = LocalPlan::new(
            &masks,
            self.long_edge_l0,
            self.o_long_l0,
            input.level,
            input.quality,
        )
        .map_err(exec_error)?;
        let output: Arc<[f32]> = if plan.stages.is_empty() {
            Arc::clone(src)
        } else {
            let (pixels, tail) = src.as_chunks::<3>();
            if !tail.is_empty()
                || (input.roi.w as usize).checked_mul(input.roi.h as usize) != Some(pixels.len())
            {
                return Err(exec_error(LocalError::ImageSize));
            }
            let planes = (self.prepare)(&masks, pixels, input.roi, input.level)?;
            let alpha: Vec<_> = planes.alpha.iter().map(Vec::as_slice).collect();
            let sources = LocalSources {
                haze: planes
                    .haze
                    .as_ref()
                    .map(|(stats, veil)| (*stats, veil.as_slice())),
                noise: planes.noise.as_ref(),
            };
            let output = plan
                .render_cpu(
                    pixels,
                    [input.roi.w, input.roi.h],
                    &alpha,
                    sources,
                    input.cancel,
                )
                .map_err(exec_error)?;
            Arc::from(output.into_flattened())
        };
        let bytes = size_of_val(output.as_ref()) as u64;
        Ok(CacheEntry::new(
            CachePayload::Cpu(output),
            bytes,
            self.id(),
            input.level,
            String::new(),
        ))
    }
}

pub(crate) fn decode_masks(p: &DevelopParams) -> Result<Vec<Mask>, ExecError> {
    let masks: Vec<Mask> = serde_json::from_value(serde_json::Value::Array(p.masks.clone()))
        .map_err(|e| ExecError::Other(format!("N14 mask: {e}")))?;
    crate::params::mask::validate_masks(&masks).map_err(|e| ExecError::Other(e.to_string()))?;
    Ok(masks)
}

pub(crate) fn exec_error(error: LocalError) -> ExecError {
    match error {
        LocalError::Cancelled => ExecError::Cancelled,
        other => ExecError::Other(other.to_string()),
    }
}
