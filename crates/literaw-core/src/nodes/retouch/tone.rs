//! SPEC-R03 portion of N15 (`skin_redness`, `skin_even`, `skin_tone`):
//! DEC-074 ordering, canonical ROI statistics & band caching, tile/preview sharing,
//! GPU pass encoding, and Lab D50 `SkinMetrics` for R06.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::many_single_char_names
)]

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, PoisonError},
};

use literaw_ai::{
    face::regions::{
        CHEEK_LEFT, CHEEK_RIGHT, EYE_CORNER_OUTER_LEFT, EYE_CORNER_OUTER_RIGHT,
        SKIN_PATCH_FOREHEAD, SKIN_PATCH_LEFT, SKIN_PATCH_RIGHT,
    },
    parsing::smoothstep,
};
pub use literaw_ai::{
    face::{
        Affine2, Face, FaceId, FaceQuality, Keypoints6, LANDMARK_COUNT, Point3N, PointN, Pose,
        RectN, regions as face_regions,
    },
    parsing::{Capability, FaceMasks, MaskClass, MaskPlane, MaskSet, MaskSource},
};
use literaw_color::{
    measure::{Mt0, delta_e_2000},
    oklab::OklabWork,
    skin::protect_weight,
};
use literaw_gpu::nodes::{
    demosaic::wgpu::{self, util::DeviceExt},
    retouch_tone::{
        ChromaSample, EvenUniforms, LayerInputs, RednessUniforms, RetouchTone, ToneUniforms,
    },
};
use literaw_retouch::{
    skin::{
        SkinParamsError,
        bands::prepare_roi,
        gauss::{fine_gaussian, normalized_gaussian},
        metrics::{FaceCrop, SkinMetrics, measure_skin, measurement_level},
        stats::robust_sigma,
    },
    tone::{
        ChromaBands, EvenPlanes, IMPL_VERSION as TONE_IMPL_VERSION, RednessBands, SkinColorStats,
        SkinEvenParams, SkinRednessParams, ToneApplication, ToneCaps, ToneLayer, TonePreset,
        ToneSample, ToneScope, apply_skin_even, apply_skin_redness, body_match_alpha, flush_mask,
        preset_def, skin_patch_mask,
    },
};

use super::skin::{
    Bands, SkinError, SkinInputs, SkinSkip, SkinTarget, crop, face_canonical_roi, intersect,
    level_scale, native_width, pack_f16, project, rows,
};
use crate::{
    graph::{CacheKey, Roi, develop::FeatureAnalysis},
    mask::coord::{CoordMap, RenderRegion},
};

const IMPL_VERSION: u32 = TONE_IMPL_VERSION;
const MAX_LEVEL: u8 = 4;
const CACHE_ENTRIES: usize = 8;
/// Minimum face width (R01 threshold, REQ-R03-20).
const MIN_FACE_WIDTH: f32 = 64.0;
/// M03 landmark index for the chin (`body_match` falloff origin).
const CHIN: u16 = 152;
/// Max deterministic ROI samples passed to `ToneApplication::prepare`.
const MAX_TONE_SAMPLES: usize = 16_384;
const MAX_BODY_DL: f32 = 0.04;

/// Inputs to an R03 pass in N15.
/// `source` is the current layer-chain input (linear Rec.2020). When earlier N15 passes
/// have already run, pass the original pre-N15 (N14) input in `n15_input` so P08
/// `protect_weight` and `SkinMetrics` use the true N15 input (REQ-R03-01, REQ-R03-15).
#[derive(Clone, Copy)]
pub struct ToneInputs<'a> {
    pub source: SkinInputs<'a>,
    pub n15_input: Option<SkinInputs<'a>>,
    /// `ResolvedContext.max_delta_l` (8.0 default, 4.0 corporate).
    pub max_delta_l: f32,
}

impl<'a> ToneInputs<'a> {
    /// Use `source` directly as both the N15 input and the current stage input,
    /// with the default context limit (`max_delta_l = 8.0`).
    #[must_use]
    pub const fn from_n15(source: SkinInputs<'a>) -> Self {
        Self {
            source,
            n15_input: None,
            max_delta_l: 8.0,
        }
    }

    /// Override `ResolvedContext.max_delta_l`.
    #[must_use]
    pub const fn with_max_delta_l(mut self, max_delta_l: f32) -> Self {
        self.max_delta_l = max_delta_l;
        self
    }

    const fn n15(self) -> SkinInputs<'a> {
        match self.n15_input {
            Some(n15) => n15,
            None => self.source,
        }
    }
}

/// One resolved R03 document layer.
/// `layer: None` represents a legacy or undecodable layer (kept as identity).
#[derive(Clone, Copy)]
pub struct ToneEdit<'a> {
    pub layer: Option<&'a ToneLayer>,
    pub face: Option<&'a Face>,
    pub canonical_roi: Roi,
    pub opacity: u8,
    pub enabled: bool,
    pub automatic: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToneStatus {
    Inactive,
    Legacy,
    Skipped(SkinSkip),
    Applied {
        low_confidence: bool,
        body_mask_unavailable: bool,
        effective_amount: u8,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    All,
    PreSmooth,
    PostSmooth,
}

struct ValidBands {
    bands: Bands,
    /// 1 where the canonical normalized Gaussian has valid support, 0 elsewhere.
    valid: Vec<u8>,
}

impl ValidBands {
    fn sample(&self, level: u8, at: [u32; 2]) -> ([f32; 4], bool) {
        let step = 2f64.powi(i32::from(level) - i32::from(self.bands.source.level));
        let position = |i: usize, origin: u32| {
            (((f64::from(at[i]) + 0.5) * step - f64::from(origin)) * self.bands.scale - 0.5)
                .clamp(0.0, f64::from(self.bands.size[i] - 1))
        };
        let (x, y) = (
            position(0, self.bands.source.x),
            position(1, self.bands.source.y),
        );
        let stride = self.bands.size[0] as usize;
        let (left, top) = (x as usize, y as usize);
        let right = (left + 1).min(stride - 1);
        let bottom = (top + 1).min(self.bands.size[1] as usize - 1);
        let (dx, dy) = (x.fract(), y.fract());
        let weights = [
            ((1.0 - dx) * (1.0 - dy), left, top),
            (dx * (1.0 - dy), right, top),
            ((1.0 - dx) * dy, left, bottom),
            (dx * dy, right, bottom),
        ];
        let valid = weights
            .into_iter()
            .all(|(w, cx, cy)| w <= 1e-6 || self.valid[cy * stride + cx] != 0);
        (self.bands.sample(level, at), valid)
    }
}

struct PreparedRedness {
    bands: ValidBands,
    sigma_a: f32,
}

struct PreparedEven {
    bands: ValidBands,
    stats: SkinColorStats,
}

struct PreparedToneRoi {
    q90_l: f32,
    face_samples: Vec<ToneSample>,
    neck_samples: Vec<ToneSample>,
}

type CacheMap<T> = Mutex<VecDeque<(CacheKey, Option<Arc<T>>)>>;

/// Session-local R03 statistics and band caches shared across preview levels and export tiles.
#[derive(Default)]
pub struct ToneNode {
    redness: CacheMap<PreparedRedness>,
    even: CacheMap<PreparedEven>,
    tone_roi: CacheMap<PreparedToneRoi>,
}

pub struct PreparedTone<'a> {
    inputs: ToneInputs<'a>,
    work: OklabWork,
    key: CacheKey,
    layers: Vec<PreparedLayer<'a>>,
    statuses: Vec<ToneStatus>,
}

struct PreparedLayer<'a> {
    face: &'a Face,
    opacity: f32,
    width_l0: f32,
    pass: Pass,
}

enum Pass {
    Redness {
        params: SkinRednessParams,
        prepared: Arc<PreparedRedness>,
    },
    Even {
        params: SkinEvenParams,
        body_match_active: bool,
        prepared: Arc<PreparedEven>,
    },
    Tone {
        preset: TonePreset,
        scope: ToneScope,
        q90_l: f32,
        caps: ToneCaps,
        canonical: RenderRegion,
        application: Box<ToneApplication>,
    },
}

impl ToneNode {
    /// Prepare all enabled R03 layers in DEC-074 order (`skin_redness` → `skin_even` → `skin_tone`),
    /// preserving document order within each type.
    ///
    /// # Errors
    /// Invalid parameters/regions, cancellation, or upstream source/mask errors.
    pub fn prepare<'a>(
        &self,
        inputs: ToneInputs<'a>,
        edits: &[ToneEdit<'a>],
    ) -> Result<PreparedTone<'a>, SkinError> {
        self.prepare_stage(inputs, edits, Stage::All)
    }

    /// Prepare only the pre-smoothing R03 layers (`skin_redness` → `skin_even`) so R01
    /// (`SkinNode`) can run between them and `skin_tone` per DEC-074.
    ///
    /// # Errors
    /// Invalid parameters/regions, cancellation, or upstream source/mask errors.
    pub fn prepare_pre_smooth<'a>(
        &self,
        inputs: ToneInputs<'a>,
        edits: &[ToneEdit<'a>],
    ) -> Result<PreparedTone<'a>, SkinError> {
        self.prepare_stage(inputs, edits, Stage::PreSmooth)
    }

    /// Prepare only the post-smoothing R03 layers (`skin_tone`), reading the post-R01 image
    /// from `inputs.source` while using `inputs.n15_input` for P08 `protect_weight` and
    /// full-stack `SkinMetrics`.
    ///
    /// # Errors
    /// Invalid parameters/regions, cancellation, or upstream source/mask errors.
    pub fn prepare_post_smooth<'a>(
        &self,
        inputs: ToneInputs<'a>,
        edits: &[ToneEdit<'a>],
    ) -> Result<PreparedTone<'a>, SkinError> {
        self.prepare_stage(inputs, edits, Stage::PostSmooth)
    }

    fn prepare_stage<'a>(
        &self,
        inputs: ToneInputs<'a>,
        edits: &[ToneEdit<'a>],
        stage: Stage,
    ) -> Result<PreparedTone<'a>, SkinError> {
        let mut result = PreparedTone {
            inputs,
            work: OklabWork::new()?,
            key: inputs.source.input_key,
            layers: Vec::new(),
            statuses: vec![ToneStatus::Inactive; edits.len()],
        };
        let mut ordered: Vec<_> = edits.iter().enumerate().collect();
        ordered.sort_by_key(|(_, edit)| match edit.layer {
            Some(ToneLayer::Redness(_)) => 0u8,
            Some(ToneLayer::Even(_)) => 1,
            Some(ToneLayer::Tone(_)) => 2,
            None => 3,
        });
        for (i, edit) in ordered {
            if !stage_includes(stage, edit.layer) {
                continue;
            }
            result.statuses[i] = self.prepare_edit(&mut result, edit)?;
        }
        inputs.source.check_cancel()?;
        Ok(result)
    }

    #[allow(clippy::too_many_lines)]
    fn prepare_edit<'a>(
        &self,
        result: &mut PreparedTone<'a>,
        edit: &ToneEdit<'a>,
    ) -> Result<ToneStatus, SkinError> {
        result.inputs.source.check_cancel()?;
        let Some(layer) = edit.layer else {
            return Ok(ToneStatus::Legacy);
        };
        validate_edit(layer, edit.opacity)?;
        if !edit.enabled || edit.opacity == 0 || is_zero_layer(layer) {
            return Ok(ToneStatus::Inactive);
        }
        let Some(face) = edit.face else {
            return Ok(ToneStatus::Skipped(SkinSkip::NoFace));
        };
        if face.quality.too_small || face.face_w_px < MIN_FACE_WIDTH {
            return Ok(ToneStatus::Skipped(SkinSkip::FaceTooSmall));
        }
        let Some(analysis) = result.inputs.source.analysis else {
            return Ok(ToneStatus::Skipped(SkinSkip::NoFace));
        };
        if analysis.masks.capability < Capability::Basic {
            return Ok(ToneStatus::Skipped(SkinSkip::NoFace));
        }
        let Some(face_plane) = analysis
            .masks
            .plane(MaskClass::FaceSkin, Some(&face.face_id))
        else {
            return Ok(ToneStatus::Skipped(SkinSkip::NoFace));
        };
        let low_confidence = face_plane.low_confidence;
        if edit.automatic && low_confidence {
            return Ok(ToneStatus::Skipped(SkinSkip::AiLowConfidence));
        }
        let width_l0 = native_width(face);
        if !width_l0.is_finite() || width_l0 <= 0.0 {
            return Err(SkinError::Region);
        }

        let canonical = result.inputs.source.canonical_region(edit.canonical_roi)?;
        let opacity = f32::from(edit.opacity) / 100.0;
        let face_count = analysis.masks.faces.len().max(analysis.faces.len());
        let reliable_body = has_reliable_body(analysis);
        let reliable_neck = has_reliable_neck(analysis, face.face_id);

        match layer {
            ToneLayer::Redness(params) => {
                let key = redness_cache_key(result, analysis, face, canonical, width_l0);
                let prepared = cache_get_or_compute(&self.redness, key, || {
                    prepare_redness_canonical(result, face, canonical, width_l0)
                })?;
                let Some(prepared) = prepared else {
                    return Ok(ToneStatus::Skipped(SkinSkip::NoFace));
                };
                let mut hash = blake3::Hasher::new();
                hash.update(b"n15-r03-redness-output")
                    .update(&key.0)
                    .update(&[params.amount, params.keep_flush, edit.opacity]);
                result.key = CacheKey(*hash.finalize().as_bytes());
                result.layers.push(PreparedLayer {
                    face,
                    opacity,
                    width_l0,
                    pass: Pass::Redness {
                        params: params.clone(),
                        prepared,
                    },
                });
                Ok(ToneStatus::Applied {
                    low_confidence,
                    body_mask_unavailable: false,
                    effective_amount: effective_pct(f32::from(params.amount) / 100.0 * opacity),
                })
            }
            ToneLayer::Even(params) => {
                let Some(patch_points) = even_landmark_hash(result.inputs.source, face) else {
                    return Ok(ToneStatus::Skipped(SkinSkip::NoFace));
                };
                let key = even_cache_key(
                    result,
                    analysis,
                    face,
                    canonical,
                    width_l0,
                    reliable_neck,
                    &patch_points,
                );
                let prepared = cache_get_or_compute(&self.even, key, || {
                    prepare_even_canonical(result, face, canonical, width_l0, reliable_neck)
                })?;
                let Some(prepared) = prepared else {
                    return Ok(ToneStatus::Skipped(SkinSkip::NoFace));
                };
                let body_possible = face_count == 1
                    && reliable_body
                    && reliable_neck
                    && prepared.stats.neck.is_some();
                let body_match_active = params.body_match > 0 && body_possible;
                let body_mask_unavailable = params.body_match > 0 && !body_match_active;
                if params.amount == 0 && !body_match_active {
                    return Ok(ToneStatus::Applied {
                        low_confidence,
                        body_mask_unavailable,
                        effective_amount: 0,
                    });
                }
                let mut hash = blake3::Hasher::new();
                hash.update(b"n15-r03-even-output").update(&key.0).update(&[
                    params.amount,
                    params.keep_flush,
                    if body_match_active {
                        params.body_match
                    } else {
                        0
                    },
                    edit.opacity,
                ]);
                result.key = CacheKey(*hash.finalize().as_bytes());
                result.layers.push(PreparedLayer {
                    face,
                    opacity,
                    width_l0,
                    pass: Pass::Even {
                        params: params.clone(),
                        body_match_active,
                        prepared,
                    },
                });
                Ok(ToneStatus::Applied {
                    low_confidence,
                    body_mask_unavailable,
                    effective_amount: effective_pct(f32::from(params.amount) / 100.0 * opacity),
                })
            }
            ToneLayer::Tone(params) => {
                let scope = ToneScope::resolve(params.apply_to, face_count, reliable_body);
                let key =
                    tone_roi_cache_key(result, analysis, face, canonical, scope, reliable_neck);
                let roi = cache_get_or_compute(&self.tone_roi, key, || {
                    prepare_tone_roi(result, face, canonical, scope, reliable_neck)
                })?;
                let Some(roi) = roi else {
                    return Ok(ToneStatus::Skipped(SkinSkip::NoFace));
                };
                let caps = ToneCaps::new(result.inputs.max_delta_l);
                let application = ToneApplication::prepare(
                    params,
                    true,
                    edit.opacity,
                    scope,
                    [&roi.face_samples, &roi.neck_samples],
                    roi.q90_l,
                    caps,
                )?;
                let amount = application.amount();
                let effective = effective_pct(amount);
                let body_mask_unavailable = scope == ToneScope::BodyMaskUnavailable;
                if amount > 0.0 {
                    let mut hash = blake3::Hasher::new();
                    hash.update(b"n15-r03-tone-output")
                        .update(&key.0)
                        .update(&[params.preset as u8, params.amount, edit.opacity])
                        .update(&amount.to_bits().to_le_bytes())
                        .update(&result.inputs.max_delta_l.to_bits().to_le_bytes());
                    result.key = CacheKey(*hash.finalize().as_bytes());
                    result.layers.push(PreparedLayer {
                        face,
                        opacity,
                        width_l0,
                        pass: Pass::Tone {
                            preset: params.preset,
                            scope,
                            q90_l: roi.q90_l,
                            caps,
                            canonical,
                            application: Box::new(application),
                        },
                    });
                }
                Ok(ToneStatus::Applied {
                    low_confidence,
                    body_mask_unavailable,
                    effective_amount: effective,
                })
            }
        }
    }
}

impl PreparedTone<'_> {
    /// Statuses in original document order.
    #[must_use]
    pub fn statuses(&self) -> &[ToneStatus] {
        &self.statuses
    }

    /// Identity of the edited image before choosing a level or tile ROI.
    #[must_use]
    pub fn key(&self) -> CacheKey {
        self.key
    }

    /// Render a destination tile on CPU using the cached canonical statistics/bands.
    ///
    /// # Errors
    /// Invalid region, upstream read or mask failure, or cancellation.
    pub fn render(&self, region: RenderRegion) -> Result<Vec<[f32; 3]>, SkinError> {
        let frame = self.inputs.source.validate_region(region)?;
        let halo = self.layers.iter().fold(0u32, |halo, layer| {
            halo.saturating_add(layer.halo(region.level))
        });
        let padded = expand(region, frame, halo);
        let mut pixels = self.inputs.source.rgb(padded)?;
        if self.layers.is_empty() {
            self.inputs.source.check_cancel()?;
            return Ok(if halo == 0 {
                pixels
            } else {
                crop(&pixels, padded, region)
            });
        }
        let n15_pixels = match self.inputs.n15_input {
            Some(n15) => n15.rgb(padded)?,
            None => pixels.clone(),
        };
        for layer in &self.layers {
            self.inputs.source.check_cancel()?;
            let Some(window) = layer.render_window(padded, frame) else {
                continue;
            };
            let mut tile = crop(&pixels, padded, window);
            let n15_tile = crop(&n15_pixels, padded, window);
            layer.apply_cpu(&self.work, self.inputs.source, &mut tile, &n15_tile, window)?;
            for (src, row) in tile
                .chunks_exact(window.w as usize)
                .zip(rows(padded, window))
            {
                pixels[row].copy_from_slice(src);
            }
        }
        self.inputs.source.check_cancel()?;
        if halo == 0 {
            Ok(pixels)
        } else {
            Ok(crop(&pixels, padded, region))
        }
    }

    /// Encode every active R03 layer for `region` on the GPU, sharing the exact same
    /// prepared canonical statistics, bands, masks, and effective Amounts as [`Self::render`].
    ///
    /// # Errors
    /// Invalid region, upstream read or mask failure, or cancellation.
    #[allow(clippy::too_many_lines)]
    pub fn encode_gpu(
        &self,
        passes: &RetouchTone,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        rgba: &wgpu::Buffer,
        n15_input: &wgpu::Buffer,
        region: RenderRegion,
    ) -> Result<wgpu::Buffer, SkinError> {
        let frame = self.inputs.source.validate_region(region)?;
        if self.layers.is_empty() {
            self.inputs.source.check_cancel()?;
            return Ok(rgba.clone());
        }
        let mut current = rgba.clone();
        // Track CPU intermediate pixels only if a redness layer needs fine detail on the tile.
        let last_redness = self
            .layers
            .iter()
            .rposition(|l| matches!(l.pass, Pass::Redness { .. }));
        let mut cpu_padded = if let Some(last) = last_redness {
            let halo = self.layers[..=last].iter().fold(0u32, |acc, layer| {
                acc.saturating_add(layer.halo(region.level))
            });
            let padded = expand(region, frame, halo);
            let pixels = self.inputs.source.rgb(padded)?;
            let n15_pixels = match self.inputs.n15_input {
                Some(n15) => n15.rgb(padded)?,
                None => pixels.clone(),
            };
            Some((padded, pixels, n15_pixels))
        } else {
            None
        };

        for (idx, layer) in self.layers.iter().enumerate() {
            self.inputs.source.check_cancel()?;
            let size = [region.w, region.h];
            match &layer.pass {
                Pass::Redness { params, prepared } => {
                    let (padded, pixels, n15_pixels) =
                        cpu_padded.as_mut().ok_or(SkinError::Region)?;
                    let samples = build_redness_gpu_samples(
                        &self.work,
                        self.inputs.source,
                        layer.face,
                        layer.width_l0,
                        prepared,
                        pixels,
                        *padded,
                        region,
                    )?;
                    let buf = upload_storage(device, "R03 redness samples", &samples);
                    current = passes.redness(
                        device,
                        encoder,
                        LayerInputs {
                            rgba: &current,
                            n15_input,
                            samples: &buf,
                        },
                        RednessUniforms {
                            size,
                            amount: f32::from(params.amount) / 100.0,
                            opacity: layer.opacity,
                            sigma_a: prepared.sigma_a,
                            keep_flush: f32::from(params.keep_flush) / 100.0,
                            pad: [0.0; 2],
                        },
                    );
                    if last_redness.is_some_and(|last| idx < last)
                        && let Some(window) = layer.render_window(*padded, frame)
                    {
                        let mut tile = crop(pixels, *padded, window);
                        let n15_tile = crop(n15_pixels, *padded, window);
                        layer.apply_cpu(
                            &self.work,
                            self.inputs.source,
                            &mut tile,
                            &n15_tile,
                            window,
                        )?;
                        for (src, row) in tile
                            .chunks_exact(window.w as usize)
                            .zip(rows(*padded, window))
                        {
                            pixels[row].copy_from_slice(src);
                        }
                    }
                }
                Pass::Even {
                    params,
                    body_match_active,
                    prepared,
                } => {
                    let samples = build_even_gpu_samples(
                        self.inputs.source,
                        layer.face,
                        layer.width_l0,
                        *body_match_active,
                        prepared,
                        region,
                    )?;
                    let buf = upload_storage(device, "R03 even samples", &samples);
                    let body_shift = if *body_match_active
                        && let Some([nl, na, nb]) = prepared.stats.neck
                    {
                        let v = f32::from(params.body_match) / 100.0;
                        let dl = (prepared.stats.l_face_med - nl).clamp(-MAX_BODY_DL, MAX_BODY_DL);
                        [
                            v * dl,
                            v * (prepared.stats.a_r - na),
                            v * (prepared.stats.b_r - nb),
                            0.0,
                        ]
                    } else {
                        [0.0; 4]
                    };
                    current = passes.even(
                        device,
                        encoder,
                        LayerInputs {
                            rgba: &current,
                            n15_input,
                            samples: &buf,
                        },
                        EvenUniforms {
                            size,
                            amount: f32::from(params.amount) / 100.0,
                            opacity: layer.opacity,
                            reference: [prepared.stats.a_r, prepared.stats.b_r],
                            keep_flush: f32::from(params.keep_flush) / 100.0,
                            pad: 0.0,
                            body_shift,
                        },
                    );
                }
                Pass::Tone {
                    preset,
                    scope,
                    q90_l,
                    caps,
                    application,
                    ..
                } => {
                    let alpha =
                        build_tone_gpu_alpha(self.inputs.source, layer.face, *scope, region)?;
                    let buf = upload_storage(device, "R03 tone alpha", &alpha);
                    let row = preset_def(*preset);
                    current = passes.tone(
                        device,
                        encoder,
                        LayerInputs {
                            rgba: &current,
                            n15_input,
                            samples: &buf,
                        },
                        ToneUniforms {
                            size,
                            amount: application.amount(),
                            q90_l: *q90_l,
                            preset: [row.dl_x100, row.dh_deg, row.kappa, row.highlight_soft],
                            max_dh_ab: caps.max_dh_ab,
                            min_c_ratio: caps.c_ratio.0,
                            max_c_ratio: caps.c_ratio.1,
                            c_floor_ok: caps.c_floor_ok,
                        },
                    );
                }
            }
        }
        self.inputs.source.check_cancel()?;
        Ok(current)
    }

    /// Measure `SkinMetrics` across the whole skin stack (from `n15_input` to after this pass)
    /// at the zoom-independent M03 measurement scale (REQ-R03-15, AC-R03-09).
    ///
    /// # Errors
    /// Invalid ROI, upstream/mask read failure, colour transform error, or cancellation.
    pub fn measure_face(&self, face: &Face, roi_l0: Roi) -> Result<Option<SkinMetrics>, SkinError> {
        let width = native_width(face);
        if !width.is_finite() || width <= 0.0 {
            return Err(SkinError::Region);
        }
        let level = measurement_level(width).min(u32::from(MAX_LEVEL)) as u8;
        let r = region_at(self.inputs.source, roi_l0, level)?;
        let face_alpha = protected_face_alpha(self.inputs.source, face, r)?;
        if face_alpha.iter().all(|&a| a == 0.0) {
            return Ok(None);
        }
        let before = self.inputs.n15().rgb(r)?;
        let after = self.render(r)?;

        let mut landmarks = [[0.0; 2]; LANDMARK_COUNT];
        let mut all_mapped = face.landmarks.is_some();
        if let Some(points) = &face.landmarks {
            let k = 2f64.powi(-i32::from(level));
            for (out, p) in landmarks.iter_mut().zip(points.iter()) {
                if let Some([x, y]) = self.inputs.source.coords.o_to_s_l0([p.x, p.y]) {
                    *out = [
                        (x * k - f64::from(r.x)) as f32,
                        (y * k - f64::from(r.y)) as f32,
                    ];
                } else {
                    all_mapped = false;
                }
            }
        }
        let mut metrics = measure_skin(
            &format!("{:016x}", face.face_id.0),
            &FaceCrop {
                width: r.w,
                height: r.h,
                before: &before,
                after: &after,
                face_skin: &face_alpha,
                landmarks: &landmarks,
                face_width: width * level_scale(level),
            },
        )?;
        if !all_mapped {
            metrics.trs = 1.0;
            metrics.trs_reliable = false;
        }

        // R03 Lab D50 (MT-1) metrics: signed mean ΔL*, mean |Δh_ab| (°), mean |ΔC*ab|.
        let mt = Mt0::new()?;
        metrics.mean_dlab = measure_mt1_dlab(&mt, &before, &after, &face_alpha);

        // Face-neck ΔE00 before/after across the full skin stack (MT-1), None without reliable neck.
        metrics.face_neck_de = if let Some(analysis) = self.inputs.source.analysis
            && has_reliable_neck(analysis, face.face_id)
        {
            let neck_alpha = protected_neck_alpha(self.inputs.source, face, r)?;
            measure_face_neck_de(&mt, &before, &after, &face_alpha, &neck_alpha)
        } else {
            None
        };

        // Effective skin_tone preset id and floored integer Amount (0..=100).
        metrics.tone_preset = None;
        metrics.tone_amount = 0;
        for layer in self.layers.iter().rev() {
            if layer.face.face_id == face.face_id
                && let Pass::Tone {
                    preset,
                    application,
                    ..
                } = &layer.pass
                && application.amount() > 0.0
                && *preset != TonePreset::Keep
            {
                metrics.tone_preset = Some(preset_id(*preset).to_owned());
                metrics.tone_amount = effective_pct(application.amount());
                break;
            }
        }
        self.inputs.source.check_cancel()?;
        Ok(Some(metrics))
    }
}

impl PreparedLayer<'_> {
    fn halo(&self, level: u8) -> u32 {
        match self.pass {
            Pass::Redness { .. } => {
                (3.0 * 0.004 * f64::from(self.width_l0 * level_scale(level))).ceil() as u32
            }
            Pass::Even { .. } | Pass::Tone { .. } => 0,
        }
    }

    fn render_window(&self, padded: RenderRegion, frame: [u32; 2]) -> Option<RenderRegion> {
        match &self.pass {
            Pass::Redness { prepared, .. } => intersect(
                padded,
                project(prepared.bands.bands.source, padded.level, frame),
            ),
            Pass::Even {
                body_match_active: false,
                prepared,
                ..
            } => intersect(
                padded,
                project(prepared.bands.bands.source, padded.level, frame),
            ),
            Pass::Even {
                body_match_active: true,
                ..
            }
            | Pass::Tone {
                scope: ToneScope::AllSkin,
                ..
            } => Some(padded),
            Pass::Tone { canonical, .. } => {
                intersect(padded, project(*canonical, padded.level, frame))
            }
        }
    }

    fn apply_cpu(
        &self,
        work: &OklabWork,
        source: SkinInputs<'_>,
        tile: &mut [[f32; 3]],
        n15_tile: &[[f32; 3]],
        window: RenderRegion,
    ) -> Result<(), SkinError> {
        let face_w = self.width_l0 * level_scale(window.level);
        match &self.pass {
            Pass::Redness { params, prepared } => {
                let face_alpha = protected_face_alpha(source, self.face, window)?;
                let (bands, valid_support) =
                    build_redness_tile_bands(work, tile, &face_alpha, prepared, window, face_w);
                if !valid_support {
                    return Ok(());
                }
                let flush = tile_flush_mask(source, self.face, window, face_w);
                let face_weight: Vec<f32> = n15_tile
                    .iter()
                    .zip(&face_alpha)
                    .map(|(&n15, &a)| {
                        if a > 0.0 && n15.iter().all(|v| v.is_finite()) {
                            protect_weight(n15, Some(a)) * self.opacity
                        } else {
                            0.0
                        }
                    })
                    .collect();
                apply_skin_redness(work, tile, &bands, &flush, &face_weight, params);
            }
            Pass::Even {
                params,
                body_match_active,
                prepared,
            } => {
                let face_alpha = protected_face_alpha(source, self.face, window)?;
                let bands = sample_even_bands(&prepared.bands, window);
                let flush = tile_flush_mask(source, self.face, window, face_w);
                let face_weight: Vec<f32> = n15_tile
                    .iter()
                    .zip(&face_alpha)
                    .map(|(&n15, &a)| {
                        if a > 0.0 && n15.iter().all(|v| v.is_finite()) {
                            protect_weight(n15, Some(a)) * self.opacity
                        } else {
                            0.0
                        }
                    })
                    .collect();
                let body_weight = if *body_match_active {
                    let body_alpha = tile_body_match_alpha(source, self.face, &face_alpha, window)?;
                    body_alpha.map(|alpha| {
                        n15_tile
                            .iter()
                            .zip(alpha)
                            .map(|(&n15, a)| {
                                if a > 0.0 && n15.iter().all(|v| v.is_finite()) {
                                    protect_weight(n15, Some(a)) * self.opacity
                                } else {
                                    0.0
                                }
                            })
                            .collect::<Vec<_>>()
                    })
                } else {
                    None
                };
                let effective_params = SkinEvenParams {
                    body_match: if body_weight.is_some() {
                        params.body_match
                    } else {
                        0
                    },
                    ..params.clone()
                };
                let planes = EvenPlanes {
                    bands: &bands,
                    flush: &flush,
                    face: &face_weight,
                    body: body_weight.as_deref(),
                };
                apply_skin_even(work, tile, &planes, &prepared.stats, &effective_params);
            }
            Pass::Tone {
                scope, application, ..
            } => {
                let masks = tone_masks(source, self.face, *scope, window)?;
                for (i, pixel) in tile.iter_mut().enumerate() {
                    if !pixel.iter().all(|v| v.is_finite())
                        || !n15_tile[i].iter().all(|v| v.is_finite())
                    {
                        continue;
                    }
                    let weight = scope.weight(
                        n15_tile[i],
                        masks.face[i],
                        masks.body.as_ref().map_or(0.0, |b| b[i]),
                        masks.protect[i],
                    );
                    if weight > 0.0 {
                        *pixel = application.apply(*pixel, weight);
                    }
                }
            }
        }
        Ok(())
    }
}

/// [`face_canonical_roi`] widened to the face's `Neck` mask, which `body_match`, the face-neck cap
/// and `face_neck_de` measure.
#[must_use]
pub fn tone_canonical_roi(
    face: &Face,
    analysis: Option<&FeatureAnalysis>,
    coords: &dyn CoordMap,
    frame: [u32; 2],
) -> Roi {
    let neck = analysis
        .filter(|a| has_reliable_neck(a, face.face_id))
        .and_then(|a| a.masks.plane(MaskClass::Neck, Some(&face.face_id)))
        .and_then(|plane| mask_bounds(&plane));
    let Some([x0, y0, x1, y1]) = neck else {
        return face_canonical_roi(face, coords, frame);
    };
    let b = face.bbox;
    let (x, y) = (b.x.min(x0), b.y.min(y0));
    let mut wide = face.clone();
    wide.bbox = RectN {
        x,
        y,
        w: (b.x + b.w).max(x1) - x,
        h: (b.y + b.h).max(y1) - y,
    };
    face_canonical_roi(&wide, coords, frame)
}

/// `[x0, y0, x1, y1]` of the non-zero texels in normalized image coordinates.
fn mask_bounds(plane: &MaskPlane) -> Option<[f32; 4]> {
    let stride = (plane.w as usize).max(1);
    let (mut min, mut max) = ([usize::MAX; 2], [0; 2]);
    for (y, row) in plane.data.chunks_exact(stride).enumerate() {
        let (Some(first), Some(last)) = (
            row.iter().position(|&v| v > 0),
            row.iter().rposition(|&v| v > 0),
        ) else {
            continue;
        };
        min = [min[0].min(first), min[1].min(y)];
        max = [max[0].max(last + 1), y + 1];
    }
    if min[0] == usize::MAX {
        return None;
    }
    let m = plane.to_analysis.m;
    let corners = [[min[0], min[1]], [max[0], min[1]], [min[0], max[1]], max].map(|[x, y]| {
        let (x, y) = (x as f32, y as f32);
        m.map(|row| row[0] * x + row[1] * y + row[2])
    });
    Some(corners.iter().fold(
        [
            f32::INFINITY,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::NEG_INFINITY,
        ],
        |[x0, y0, x1, y1], &[x, y]| [x0.min(x), y0.min(y), x1.max(x), y1.max(y)],
    ))
}

fn stage_includes(stage: Stage, layer: Option<&ToneLayer>) -> bool {
    matches!(
        (stage, layer),
        (Stage::All, _)
            | (_, None)
            | (
                Stage::PreSmooth,
                Some(ToneLayer::Redness(_) | ToneLayer::Even(_))
            )
            | (Stage::PostSmooth, Some(ToneLayer::Tone(_)))
    )
}

fn validate_edit(layer: &ToneLayer, opacity: u8) -> Result<(), SkinError> {
    if opacity > 100 {
        return Err(SkinParamsError::OutOfRange("opacity").into());
    }
    let checks: [(&'static str, u8); 3] = match layer {
        ToneLayer::Even(p) => [
            ("amount", p.amount),
            ("keep_flush", p.keep_flush),
            ("body_match", p.body_match),
        ],
        ToneLayer::Redness(p) => [("amount", p.amount), ("keep_flush", p.keep_flush), ("", 0)],
        ToneLayer::Tone(p) => [("amount", p.amount), ("", 0), ("", 0)],
    };
    if let Some(&(field, _)) = checks.iter().find(|&&(_, v)| v > 100) {
        return Err(SkinParamsError::OutOfRange(field).into());
    }
    Ok(())
}

fn is_zero_layer(layer: &ToneLayer) -> bool {
    match layer {
        ToneLayer::Redness(p) => p.amount == 0,
        ToneLayer::Even(p) => p.amount == 0 && p.body_match == 0,
        ToneLayer::Tone(p) => p.preset == TonePreset::Keep || p.amount == 0,
    }
}

fn has_reliable_body(analysis: &FeatureAnalysis) -> bool {
    analysis.masks.capability >= Capability::Reduced
        && analysis
            .masks
            .plane(MaskClass::BodySkin, None)
            .is_some_and(|p| !p.low_confidence)
}

fn has_reliable_neck(analysis: &FeatureAnalysis, face_id: FaceId) -> bool {
    analysis.masks.capability >= Capability::Reduced
        && analysis
            .masks
            .plane(MaskClass::Neck, Some(&face_id))
            .is_some_and(|p| !p.low_confidence)
}

fn preset_id(preset: TonePreset) -> &'static str {
    match preset {
        TonePreset::Keep => "keep",
        TonePreset::CoolWhite => "cool_white",
        TonePreset::WarmWhite => "warm_white",
        TonePreset::Cream => "cream",
        TonePreset::Honey => "honey",
    }
}

fn effective_pct(normalized: f32) -> u8 {
    if !normalized.is_finite() || normalized <= 0.0 {
        return 0;
    }
    // Tiny epsilon avoids 57 / 100 * 100 rounding down to 56 while preserving floor semantics.
    ((f64::from(normalized) * 100.0 + 1e-5).floor() as u8).min(100)
}

fn cache_get_or_compute<T>(
    cache: &CacheMap<T>,
    key: CacheKey,
    compute: impl FnOnce() -> Result<Option<T>, SkinError>,
) -> Result<Option<Arc<T>>, SkinError> {
    {
        let mut guard = cache.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(pos) = guard.iter().position(|(k, _)| *k == key)
            && let Some(entry) = guard.remove(pos)
        {
            let value = entry.1.clone();
            guard.push_front(entry);
            return Ok(value);
        }
    }
    let computed = compute()?.map(Arc::new);
    let mut guard = cache.lock().unwrap_or_else(PoisonError::into_inner);
    if !guard.iter().any(|(k, _)| *k == key) {
        guard.push_front((key, computed.clone()));
        guard.truncate(CACHE_ENTRIES);
    }
    Ok(computed)
}

fn redness_cache_key(
    result: &PreparedTone<'_>,
    analysis: &FeatureAnalysis,
    face: &Face,
    canonical: RenderRegion,
    width_l0: f32,
) -> CacheKey {
    let mut hash = blake3::Hasher::new();
    hash.update(b"n15-r03-redness")
        .update(&IMPL_VERSION.to_le_bytes())
        .update(&result.key.0)
        .update(&analysis.key)
        .update(&face.face_id.0.to_le_bytes());
    for n in [
        u32::from(canonical.level),
        canonical.x,
        canonical.y,
        canonical.w,
        canonical.h,
        result.inputs.source.frame[0],
        result.inputs.source.frame[1],
        width_l0.to_bits(),
    ] {
        hash.update(&n.to_le_bytes());
    }
    CacheKey(*hash.finalize().as_bytes())
}

fn even_cache_key(
    result: &PreparedTone<'_>,
    analysis: &FeatureAnalysis,
    face: &Face,
    canonical: RenderRegion,
    width_l0: f32,
    reliable_neck: bool,
    patch_hash: &[u8; 32],
) -> CacheKey {
    let mut hash = blake3::Hasher::new();
    hash.update(b"n15-r03-even")
        .update(&IMPL_VERSION.to_le_bytes())
        .update(&result.key.0)
        .update(&analysis.key)
        .update(&face.face_id.0.to_le_bytes())
        .update(&[u8::from(reliable_neck)])
        .update(patch_hash);
    for n in [
        u32::from(canonical.level),
        canonical.x,
        canonical.y,
        canonical.w,
        canonical.h,
        result.inputs.source.frame[0],
        result.inputs.source.frame[1],
        width_l0.to_bits(),
    ] {
        hash.update(&n.to_le_bytes());
    }
    CacheKey(*hash.finalize().as_bytes())
}

fn tone_roi_cache_key(
    result: &PreparedTone<'_>,
    analysis: &FeatureAnalysis,
    face: &Face,
    canonical: RenderRegion,
    scope: ToneScope,
    reliable_neck: bool,
) -> CacheKey {
    let scope_byte = match scope {
        ToneScope::AllSkin => 0u8,
        ToneScope::FaceOnly => 1,
        ToneScope::BodyMaskUnavailable => 2,
    };
    let mut hash = blake3::Hasher::new();
    hash.update(b"n15-r03-tone-roi")
        .update(&IMPL_VERSION.to_le_bytes())
        .update(&result.inputs.n15().input_key.0)
        .update(&result.key.0)
        .update(&analysis.key)
        .update(&face.face_id.0.to_le_bytes())
        .update(&[scope_byte, u8::from(reliable_neck)]);
    for n in [
        u32::from(canonical.level),
        canonical.x,
        canonical.y,
        canonical.w,
        canonical.h,
        result.inputs.source.frame[0],
        result.inputs.source.frame[1],
    ] {
        hash.update(&n.to_le_bytes());
    }
    CacheKey(*hash.finalize().as_bytes())
}

fn prepare_redness_canonical(
    result: &PreparedTone<'_>,
    face: &Face,
    canonical: RenderRegion,
    width_l0: f32,
) -> Result<Option<PreparedRedness>, SkinError> {
    let pixels = result.render(canonical)?;
    let face_alpha = protected_face_alpha(result.inputs.source, face, canonical)?;
    let mut a_plane = Vec::with_capacity(pixels.len());
    let mut b_plane = Vec::with_capacity(pixels.len());
    let mut support = Vec::with_capacity(pixels.len());
    for (&px, &alpha) in pixels.iter().zip(&face_alpha) {
        if alpha > 0.0 && px.iter().all(|v| v.is_finite()) {
            let s = smoothstep(0.3, 0.7, alpha);
            if s > 0.0 {
                let lab = result.work.from_work(px.map(f64::from));
                a_plane.push(lab[1] as f32);
                b_plane.push(lab[2] as f32);
                support.push(s);
                continue;
            }
        }
        a_plane.push(0.0);
        b_plane.push(0.0);
        support.push(0.0);
    }
    let width = width_l0 * level_scale(canonical.level);
    let (Some(roi_a), Some(roi_b)) = (
        prepare_roi(&a_plane, &support, canonical.w, canonical.h, width),
        prepare_roi(&b_plane, &support, canonical.w, canonical.h, width),
    ) else {
        return Ok(None);
    };
    let (w, h) = (roi_a.width, roi_a.height);
    let sigma_a = robust_sigma(&roi_a.luminance, &roi_a.support);
    let median_a = weighted_quantile(
        roi_a
            .luminance
            .iter()
            .copied()
            .zip(roi_a.support.iter().copied()),
        0.5,
    )
    .unwrap_or_default();
    let clean: Vec<f32> = roi_a
        .luminance
        .iter()
        .zip(&roi_a.support)
        .map(|(&a, &s)| s * (1.0 - smoothstep(0.0, 2.0 * sigma_a, a - median_a)))
        .collect();
    let sigma = 0.05 * roi_a.face_width;
    let ones = vec![1.0_f32; roi_a.luminance.len()];
    let base_a = normalized_gaussian(&roi_a.luminance, &clean, w, h, sigma);
    let base_b = normalized_gaussian(&roi_b.luminance, &clean, w, h, sigma);
    let cover = normalized_gaussian(&ones, &clean, w, h, sigma);
    let data = base_a
        .into_iter()
        .zip(base_b)
        .map(|(a, b)| [a, b, 0.0, 0.0].map(pack_f16))
        .collect();
    let valid = cover.into_iter().map(|c| u8::from(c > 0.999)).collect();
    let bands = ValidBands {
        bands: Bands {
            source: RenderRegion {
                x: canonical.x + roi_a.x,
                y: canonical.y + roi_a.y,
                w: roi_a.source_width,
                h: roi_a.source_height,
                ..canonical
            },
            size: [w, h],
            scale: roi_a.scale,
            data,
            sigma: [sigma_a, 0.0, 0.0],
        },
        valid,
    };
    result.inputs.source.check_cancel()?;
    Ok(Some(PreparedRedness { bands, sigma_a }))
}

fn prepare_even_canonical(
    result: &PreparedTone<'_>,
    face: &Face,
    canonical: RenderRegion,
    width_l0: f32,
    reliable_neck: bool,
) -> Result<Option<PreparedEven>, SkinError> {
    let pixels = result.render(canonical)?;
    let face_alpha = protected_face_alpha(result.inputs.source, face, canonical)?;
    let mut l_plane = Vec::with_capacity(pixels.len());
    let mut a_plane = Vec::with_capacity(pixels.len());
    let mut b_plane = Vec::with_capacity(pixels.len());
    let mut support = Vec::with_capacity(pixels.len());
    for (&px, &alpha) in pixels.iter().zip(&face_alpha) {
        if alpha > 0.0 && px.iter().all(|v| v.is_finite()) {
            let s = smoothstep(0.3, 0.7, alpha);
            if s > 0.0 {
                let lab = result.work.from_work(px.map(f64::from));
                l_plane.push(lab[0] as f32);
                a_plane.push(lab[1] as f32);
                b_plane.push(lab[2] as f32);
                support.push(s);
                continue;
            }
        }
        l_plane.push(0.0);
        a_plane.push(0.0);
        b_plane.push(0.0);
        support.push(0.0);
    }
    let width = width_l0 * level_scale(canonical.level);
    let (Some(roi_l), Some(roi_a), Some(roi_b)) = (
        prepare_roi(&l_plane, &support, canonical.w, canonical.h, width),
        prepare_roi(&a_plane, &support, canonical.w, canonical.h, width),
        prepare_roi(&b_plane, &support, canonical.w, canonical.h, width),
    ) else {
        return Ok(None);
    };
    let roi_lab: Vec<[f32; 3]> = roi_l
        .luminance
        .iter()
        .zip(&roi_a.luminance)
        .zip(&roi_b.luminance)
        .map(|((&l, &a), &b)| [l, a, b])
        .collect();
    let chroma = ChromaBands::new(
        &roi_lab,
        &roi_l.support,
        roi_l.width,
        roi_l.height,
        roi_l.face_width,
    );
    let origin = [canonical.x + roi_l.x, canonical.y + roi_l.y];
    let required = even_required_landmarks();
    let Some(roi_landmarks) = map_landmarks(
        result.inputs.source,
        face,
        canonical.level,
        origin,
        roi_l.scale,
        &required,
    ) else {
        return Ok(None);
    };
    let patches = skin_patch_mask(&roi_landmarks, roi_l.width, roi_l.height);
    let face_id_hex = format!("{:016x}", face.face_id.0);
    let Some(mut stats) = SkinColorStats::measure(
        &face_id_hex,
        &roi_lab,
        &roi_l.support,
        &chroma,
        &patches,
        None,
    ) else {
        return Ok(None);
    };
    // Measure neck median on the full canonical region so neck pixels beyond 0.24·W_f are kept.
    if reliable_neck {
        let neck_alpha = protected_neck_alpha(result.inputs.source, face, canonical)?;
        stats.neck = neck_oklab_median(&result.work, &pixels, &neck_alpha);
    }
    let data = chroma
        .fine
        .into_iter()
        .zip(chroma.coarse)
        .map(|([fa, fb], [ca, cb])| [fa, fb, ca, cb].map(pack_f16))
        .collect();
    let valid = chroma.valid.into_iter().map(u8::from).collect();
    let bands = ValidBands {
        bands: Bands {
            source: RenderRegion {
                x: origin[0],
                y: origin[1],
                w: roi_l.source_width,
                h: roi_l.source_height,
                ..canonical
            },
            size: [roi_l.width, roi_l.height],
            scale: roi_l.scale,
            data,
            sigma: [stats.sigma_a, 0.0, 0.0],
        },
        valid,
    };
    result.inputs.source.check_cancel()?;
    Ok(Some(PreparedEven { bands, stats }))
}

fn prepare_tone_roi(
    result: &PreparedTone<'_>,
    face: &Face,
    canonical: RenderRegion,
    scope: ToneScope,
    reliable_neck: bool,
) -> Result<Option<PreparedToneRoi>, SkinError> {
    let layer_rgb = result.render(canonical)?;
    let n15_rgb = match result.inputs.n15_input {
        Some(n15) => n15.rgb(canonical)?,
        None if result.layers.is_empty() => layer_rgb.clone(),
        None => result.inputs.source.rgb(canonical)?,
    };
    let masks = tone_masks(result.inputs.source, face, scope, canonical)?;
    let neck_alpha = if reliable_neck {
        Some(protected_neck_alpha(result.inputs.source, face, canonical)?)
    } else {
        None
    };

    let mut l_support = Vec::new();
    let mut l_alpha = Vec::new();
    let mut face_samples = Vec::new();
    let mut neck_samples = Vec::new();

    for i in 0..layer_rgb.len() {
        let px = layer_rgb[i];
        let n15 = n15_rgb[i];
        if !px.iter().all(|v| v.is_finite()) || !n15.iter().all(|v| v.is_finite()) {
            continue;
        }
        let f_prot = masks.face[i].min(1.0 - masks.protect[i]);
        let n_prot = neck_alpha.as_ref().map_or(0.0, |n| n[i]);
        if f_prot <= 0.0 && n_prot <= 0.0 {
            continue;
        }
        let weight = scope.weight(
            n15,
            masks.face[i],
            masks.body.as_ref().map_or(0.0, |b| b[i]),
            masks.protect[i],
        );
        if f_prot > 0.0 {
            let l = result.work.from_work(px.map(f64::from))[0] as f32;
            let s = smoothstep(0.3, 0.7, f_prot);
            if s > 0.0 {
                l_support.push((l, s));
            }
            l_alpha.push((l, f_prot));
            face_samples.push(ToneSample {
                pixel: px,
                weight,
                alpha: f_prot,
            });
        }
        if n_prot > 0.0 {
            neck_samples.push(ToneSample {
                pixel: px,
                weight,
                alpha: n_prot,
            });
        }
    }
    if face_samples.is_empty() {
        return Ok(None);
    }
    let Some(q90_l) = weighted_quantile(l_support.into_iter(), 0.9)
        .or_else(|| weighted_quantile(l_alpha.into_iter(), 0.9))
    else {
        return Ok(None);
    };
    subsample_deterministic(&mut face_samples, MAX_TONE_SAMPLES);
    subsample_deterministic(&mut neck_samples, MAX_TONE_SAMPLES);
    result.inputs.source.check_cancel()?;
    Ok(Some(PreparedToneRoi {
        q90_l,
        face_samples,
        neck_samples,
    }))
}

fn subsample_deterministic<T>(items: &mut Vec<T>, limit: usize) {
    if items.len() <= limit {
        return;
    }
    let step = items.len().div_ceil(limit);
    let mut out = Vec::with_capacity(items.len().div_ceil(step));
    for (keep, item) in items.drain(..).enumerate() {
        if keep.is_multiple_of(step) {
            out.push(item);
        }
    }
    *items = out;
}

fn build_redness_tile_bands(
    work: &OklabWork,
    pixels: &[[f32; 3]],
    face_alpha: &[f32],
    prepared: &PreparedRedness,
    window: RenderRegion,
    face_w: f32,
) -> (RednessBands, bool) {
    let n = pixels.len();
    let mut a_plane = vec![0.0_f32; n];
    let mut b_plane = vec![0.0_f32; n];
    let mut support = vec![0.0_f32; n];
    let mut any = false;
    for (i, (&px, &alpha)) in pixels.iter().zip(face_alpha).enumerate() {
        if alpha > 0.0 && px.iter().all(|v| v.is_finite()) {
            let s = smoothstep(0.3, 0.7, alpha);
            if s > 0.0 {
                let lab = work.from_work(px.map(f64::from));
                a_plane[i] = lab[1] as f32;
                b_plane[i] = lab[2] as f32;
                support[i] = s;
                any = true;
            }
        }
    }
    if !any {
        return (
            RednessBands {
                base: vec![[0.0; 2]; n],
                detail: vec![[0.0; 2]; n],
                valid: vec![false; n],
                sigma_a: prepared.sigma_a,
            },
            false,
        );
    }
    let (w, h) = (window.w, window.h);
    let detail = |x: &[f32], k: f32| fine_gaussian(x, &support, w, h, k * face_w);
    let ones = vec![1.0_f32; n];
    let wide_a = detail(&a_plane, 0.004);
    let wide_b = detail(&b_plane, 0.004);
    let thin_a = detail(&a_plane, 0.001);
    let thin_b = detail(&b_plane, 0.001);
    let detail_cover = detail(&ones, 0.004);

    let mut base = Vec::with_capacity(n);
    let mut detail_ab = Vec::with_capacity(n);
    let mut valid = Vec::with_capacity(n);
    for i in 0..n {
        let at = [
            window.x + (i % w as usize) as u32,
            window.y + (i / w as usize) as u32,
        ];
        let (sampled, base_valid) = prepared.bands.sample(window.level, at);
        base.push([sampled[0], sampled[1]]);
        let chosen = if thin_a[i] > wide_a[i] {
            [thin_a[i], thin_b[i]]
        } else {
            [wide_a[i], wide_b[i]]
        };
        detail_ab.push(chosen);
        valid.push(base_valid && detail_cover[i] > 0.999);
    }
    (
        RednessBands {
            base,
            detail: detail_ab,
            valid,
            sigma_a: prepared.sigma_a,
        },
        true,
    )
}

#[allow(clippy::too_many_arguments)]
fn build_redness_gpu_samples(
    work: &OklabWork,
    source: SkinInputs<'_>,
    face: &Face,
    width_l0: f32,
    prepared: &PreparedRedness,
    padded_pixels: &[[f32; 3]],
    padded: RenderRegion,
    region: RenderRegion,
) -> Result<Vec<ChromaSample>, SkinError> {
    let face_alpha_padded = protected_face_alpha(source, face, padded)?;
    let face_w = width_l0 * level_scale(region.level);
    let (bands, _) = build_redness_tile_bands(
        work,
        padded_pixels,
        &face_alpha_padded,
        prepared,
        padded,
        face_w,
    );
    let flush = tile_flush_mask(source, face, region, face_w);
    let mut out = Vec::with_capacity((region.w * region.h) as usize);
    let mut flush_idx = 0usize;
    for row in rows(padded, region) {
        for idx in row {
            out.push(ChromaSample {
                fine: bands.detail[idx],
                coarse: bands.base[idx],
                flush: flush[flush_idx],
                face_alpha: face_alpha_padded[idx],
                body_alpha: 0.0,
                valid: u32::from(bands.valid[idx]),
            });
            flush_idx += 1;
        }
    }
    Ok(out)
}

fn sample_even_bands(bands: &ValidBands, window: RenderRegion) -> ChromaBands {
    let n = (window.w * window.h) as usize;
    let mut fine = Vec::with_capacity(n);
    let mut coarse = Vec::with_capacity(n);
    let mut valid = Vec::with_capacity(n);
    let frame_bounds = project(bands.bands.source, window.level, [u32::MAX, u32::MAX]);
    for y in window.y..window.y + window.h {
        for x in window.x..window.x + window.w {
            let inside = x >= frame_bounds.x
                && x < frame_bounds.x + frame_bounds.w
                && y >= frame_bounds.y
                && y < frame_bounds.y + frame_bounds.h;
            if inside {
                let ([fa, fb, ca, cb], ok) = bands.sample(window.level, [x, y]);
                fine.push([fa, fb]);
                coarse.push([ca, cb]);
                valid.push(ok);
            } else {
                fine.push([0.0; 2]);
                coarse.push([0.0; 2]);
                valid.push(false);
            }
        }
    }
    ChromaBands {
        fine,
        coarse,
        valid,
    }
}

fn build_even_gpu_samples(
    source: SkinInputs<'_>,
    face: &Face,
    width_l0: f32,
    body_match_active: bool,
    prepared: &PreparedEven,
    region: RenderRegion,
) -> Result<Vec<ChromaSample>, SkinError> {
    let face_w = width_l0 * level_scale(region.level);
    let face_alpha = protected_face_alpha(source, face, region)?;
    let bands = sample_even_bands(&prepared.bands, region);
    let flush = tile_flush_mask(source, face, region, face_w);
    let body = if body_match_active {
        tile_body_match_alpha(source, face, &face_alpha, region)?
    } else {
        None
    };
    Ok((0..face_alpha.len())
        .map(|i| ChromaSample {
            fine: bands.fine[i],
            coarse: bands.coarse[i],
            flush: flush[i],
            face_alpha: face_alpha[i],
            body_alpha: body.as_ref().map_or(0.0, |b| b[i]),
            valid: u32::from(bands.valid[i]),
        })
        .collect())
}

fn build_tone_gpu_alpha(
    source: SkinInputs<'_>,
    face: &Face,
    scope: ToneScope,
    region: RenderRegion,
) -> Result<Vec<f32>, SkinError> {
    let masks = tone_masks(source, face, scope, region)?;
    Ok((0..masks.face.len())
        .map(|i| {
            let skin = if scope == ToneScope::AllSkin {
                masks.face[i].max(masks.body.as_ref().map_or(0.0, |b| b[i]))
            } else {
                masks.face[i]
            };
            skin.min(1.0 - masks.protect[i])
        })
        .collect())
}

fn upload_storage<T: bytemuck::Pod>(
    device: &wgpu::Device,
    label: &str,
    data: &[T],
) -> wgpu::Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(label),
        contents: bytemuck::cast_slice(data),
        usage: wgpu::BufferUsages::STORAGE,
    })
}

fn mask_plane_alpha(
    source: SkinInputs<'_>,
    class: MaskClass,
    face: Option<&FaceId>,
    r: RenderRegion,
) -> Result<Vec<f32>, SkinError> {
    let Some(analysis) = source.analysis else {
        return Ok(vec![0.0; (r.w * r.h) as usize]);
    };
    let plane = analysis.mask_at(class, face, r, source.cancel);
    source.check_cancel()?;
    let (_, plane) = plane?;
    Ok(plane.into_iter().map(|v| f32::from(v) / 255.0).collect())
}

fn protected_face_alpha(
    source: SkinInputs<'_>,
    face: &Face,
    r: RenderRegion,
) -> Result<Vec<f32>, SkinError> {
    let mut face_alpha = source.alpha(SkinTarget::Face(face), false, r)?;
    let protect = mask_plane_alpha(source, MaskClass::Protect, Some(&face.face_id), r)?;
    for (a, p) in face_alpha.iter_mut().zip(protect) {
        *a = a.min(1.0 - p).clamp(0.0, 1.0);
    }
    Ok(face_alpha)
}

fn protected_neck_alpha(
    source: SkinInputs<'_>,
    face: &Face,
    r: RenderRegion,
) -> Result<Vec<f32>, SkinError> {
    let mut neck = mask_plane_alpha(source, MaskClass::Neck, Some(&face.face_id), r)?;
    let protect = mask_plane_alpha(source, MaskClass::Protect, Some(&face.face_id), r)?;
    for (a, p) in neck.iter_mut().zip(protect) {
        *a = a.min(1.0 - p).clamp(0.0, 1.0);
    }
    Ok(neck)
}

struct ToneMasks {
    face: Vec<f32>,
    body: Option<Vec<f32>>,
    protect: Vec<f32>,
}

fn tone_masks(
    source: SkinInputs<'_>,
    face: &Face,
    scope: ToneScope,
    r: RenderRegion,
) -> Result<ToneMasks, SkinError> {
    let face_alpha = source.alpha(SkinTarget::Face(face), false, r)?;
    let protect = mask_plane_alpha(source, MaskClass::Protect, Some(&face.face_id), r)?;
    let body = if scope == ToneScope::AllSkin {
        Some(mask_plane_alpha(source, MaskClass::BodySkin, None, r)?)
    } else {
        None
    };
    Ok(ToneMasks {
        face: face_alpha,
        body,
        protect,
    })
}

fn tile_body_match_alpha(
    source: SkinInputs<'_>,
    face: &Face,
    face_alpha: &[f32],
    window: RenderRegion,
) -> Result<Option<Vec<f32>>, SkinError> {
    let Some(landmarks) = map_landmarks(
        source,
        face,
        window.level,
        [window.x, window.y],
        1.0,
        &[EYE_CORNER_OUTER_LEFT, EYE_CORNER_OUTER_RIGHT, CHIN],
    ) else {
        return Ok(None);
    };
    let mut body = mask_plane_alpha(source, MaskClass::BodySkin, None, window)?;
    let protect = mask_plane_alpha(source, MaskClass::Protect, Some(&face.face_id), window)?;
    for (b, p) in body.iter_mut().zip(protect) {
        *b = b.min(1.0 - p).clamp(0.0, 1.0);
    }
    let face_h = face.face_h_px * level_scale(window.level);
    Ok(Some(body_match_alpha(
        &body, face_alpha, &landmarks, window.w, window.h, face_h,
    )))
}

fn tile_flush_mask(
    source: SkinInputs<'_>,
    face: &Face,
    window: RenderRegion,
    face_w: f32,
) -> Vec<f32> {
    let required = [
        CHEEK_LEFT,
        CHEEK_RIGHT,
        EYE_CORNER_OUTER_LEFT,
        EYE_CORNER_OUTER_RIGHT,
    ];
    let Some(landmarks) = map_landmarks(
        source,
        face,
        window.level,
        [window.x, window.y],
        1.0,
        &required,
    ) else {
        return vec![0.0; (window.w * window.h) as usize];
    };
    flush_mask(&landmarks, window.w, window.h, face_w)
}

fn even_required_landmarks() -> Vec<u16> {
    let mut out = Vec::new();
    for patch in [SKIN_PATCH_LEFT, SKIN_PATCH_RIGHT, SKIN_PATCH_FOREHEAD] {
        out.extend_from_slice(patch);
    }
    out.extend_from_slice(&[
        CHEEK_LEFT,
        CHEEK_RIGHT,
        EYE_CORNER_OUTER_LEFT,
        EYE_CORNER_OUTER_RIGHT,
    ]);
    out
}

fn even_landmark_hash(source: SkinInputs<'_>, face: &Face) -> Option<[u8; 32]> {
    let points = face.landmarks.as_ref()?;
    let mut hash = blake3::Hasher::new();
    for idx in even_required_landmarks() {
        let p = points[usize::from(idx)];
        let [x, y] = source.coords.o_to_s_l0([p.x, p.y])?;
        hash.update(&x.to_bits().to_le_bytes());
        hash.update(&y.to_bits().to_le_bytes());
    }
    Some(*hash.finalize().as_bytes())
}

fn map_landmarks(
    source: SkinInputs<'_>,
    face: &Face,
    level: u8,
    origin: [u32; 2],
    roi_scale: f64,
    required: &[u16],
) -> Option<[[f32; 2]; LANDMARK_COUNT]> {
    let points = face.landmarks.as_ref()?;
    let scale = f64::from(level_scale(level));
    let mut out = [[0.0_f32; 2]; LANDMARK_COUNT];
    for &idx in required {
        let p = points[usize::from(idx)];
        let [x, y] = source.coords.o_to_s_l0([p.x, p.y])?;
        out[usize::from(idx)] = [
            ((x * scale - f64::from(origin[0])) * roi_scale) as f32,
            ((y * scale - f64::from(origin[1])) * roi_scale) as f32,
        ];
    }
    Some(out)
}

fn neck_oklab_median(work: &OklabWork, rgb: &[[f32; 3]], alpha: &[f32]) -> Option<[f32; 3]> {
    let mut samples = [Vec::new(), Vec::new(), Vec::new()];
    for (&px, &a) in rgb.iter().zip(alpha) {
        if a > 0.0 && px.iter().all(|v| v.is_finite()) {
            let lab = work.from_work(px.map(f64::from));
            for c in 0..3 {
                samples[c].push((lab[c] as f32, a));
            }
        }
    }
    Some([
        weighted_quantile(samples[0].iter().copied(), 0.5)?,
        weighted_quantile(samples[1].iter().copied(), 0.5)?,
        weighted_quantile(samples[2].iter().copied(), 0.5)?,
    ])
}

fn weighted_quantile(samples: impl Iterator<Item = (f32, f32)>, q: f64) -> Option<f32> {
    let mut samples: Vec<_> = samples.filter(|&(x, w)| x.is_finite() && w > 0.0).collect();
    samples.sort_unstable_by(|x, y| x.0.total_cmp(&y.0));
    let target = q * samples.iter().map(|s| f64::from(s.1)).sum::<f64>();
    let mut seen = 0.0;
    samples
        .iter()
        .find(|s| {
            seen += f64::from(s.1);
            seen >= target
        })
        .map(|s| s.0)
}

fn measure_mt1_dlab(mt: &Mt0, before: &[[f32; 3]], after: &[[f32; 3]], alpha: &[f32]) -> [f32; 3] {
    let (mut dl, mut dh, mut dc, mut total) = (0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64);
    for ((&b, &a), &w) in before.iter().zip(after).zip(alpha) {
        if w <= 0.0 || !b.iter().chain(&a).all(|v| v.is_finite()) {
            continue;
        }
        let lb = mt.mt1(b);
        let la = mt.mt1(a);
        let cb = lb[1].hypot(lb[2]);
        let ca = la[1].hypot(la[2]);
        let hue_diff = if cb.min(ca) > 1e-3 {
            let hb = lb[2].atan2(lb[1]).to_degrees();
            let ha = la[2].atan2(la[1]).to_degrees();
            ((ha - hb + 540.0).rem_euclid(360.0) - 180.0).abs()
        } else {
            0.0
        };
        let wf = f64::from(w);
        dl += wf * (la[0] - lb[0]);
        dh += wf * hue_diff;
        dc += wf * (ca - cb).abs();
        total += wf;
    }
    if total > 0.0 {
        [
            (dl / total) as f32,
            (dh / total) as f32,
            (dc / total) as f32,
        ]
    } else {
        [0.0; 3]
    }
}

fn measure_face_neck_de(
    mt: &Mt0,
    before: &[[f32; 3]],
    after: &[[f32; 3]],
    face_alpha: &[f32],
    neck_alpha: &[f32],
) -> Option<[f32; 2]> {
    let mean_mt1 = |rgb: &[[f32; 3]], alpha: &[f32]| -> Option<[f64; 3]> {
        let (mut sum, mut total) = ([0.0_f64; 3], 0.0_f64);
        for (&px, &w) in rgb.iter().zip(alpha) {
            if w > 0.0 && px.iter().all(|v| v.is_finite()) {
                let wf = f64::from(w);
                for (s, v) in sum.iter_mut().zip(mt.mt1(px)) {
                    *s += wf * v;
                }
                total += wf;
            }
        }
        (total > 0.0).then(|| sum.map(|v| v / total))
    };
    let (bf, bn) = (mean_mt1(before, face_alpha)?, mean_mt1(before, neck_alpha)?);
    let (af, an) = (mean_mt1(after, face_alpha)?, mean_mt1(after, neck_alpha)?);
    Some([delta_e_2000(bf, bn) as f32, delta_e_2000(af, an) as f32])
}

fn region_at(source: SkinInputs<'_>, roi: Roi, level: u8) -> Result<RenderRegion, SkinError> {
    let l0 = RenderRegion {
        level: 0,
        x: roi.x,
        y: roi.y,
        w: roi.w,
        h: roi.h,
    };
    source.validate_region(l0)?;
    Ok(project(
        l0,
        level,
        source.frame.map(|n| n.div_ceil(1 << level)),
    ))
}

fn expand(r: RenderRegion, [w, h]: [u32; 2], halo: u32) -> RenderRegion {
    let (x, y) = (r.x.saturating_sub(halo), r.y.saturating_sub(halo));
    let right = (r.x + r.w).saturating_add(halo).min(w);
    let bottom = (r.y + r.h).saturating_add(halo).min(h);
    RenderRegion {
        x,
        y,
        w: right - x,
        h: bottom - y,
        ..r
    }
}
