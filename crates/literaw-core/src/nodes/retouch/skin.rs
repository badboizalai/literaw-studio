//! R01 portion of N15: prepare from N14, then recombine at any preview or export level.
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
    face::{Face, FaceId, LANDMARK_COUNT},
    parsing::{MaskClass, ParseError, smoothstep},
};
use literaw_color::{ColorError, oklab::OklabWork};
use literaw_retouch::skin::{
    DnbManualParams, LEVEL_CAP, SkinLayer, SkinMode, SkinParamsError, SkinSmoothParams,
    bands::prepare_roi,
    dnb::{dnb_delta, neutral_gray_deltas, observe_view, prepare_dnb},
    gauss::{fine_gaussian, normalized_gaussian},
    metrics::{FaceCrop, SkinMetrics, measure_skin, measurement_level},
    smooth::{apply_delta, freqsep_band_deltas, highpass_band_deltas},
    stats::robust_sigma,
};
use tokio_util::sync::CancellationToken;

use super::manual::apply_manual;
use crate::{
    graph::{CacheKey, Roi, develop::FeatureAnalysis},
    mask::coord::{CoordMap, RenderRegion},
    params::mask::MaskError,
};

const IMPL_VERSION: u32 = 1;
const MAX_LEVEL: u8 = 4;
// Each ROI holds at most four 1024² f16 planes. Keep up to 64 MiB resident.
const CACHE_ENTRIES: usize = 8;
const FINE_SIGMA: f32 = 0.006;

type RegionReader<'a, T> = dyn Fn(RenderRegion) -> Result<Vec<T>, SkinError> + Sync + 'a;
type CachedBands = (CacheKey, Option<Arc<Bands>>);

#[derive(Debug, thiserror::Error)]
pub enum SkinError {
    #[error("skin render cancelled")]
    Cancelled,
    #[error("invalid skin region or plane dimensions")]
    Region,
    #[error("upstream skin input: {0}")]
    Source(String),
    #[error(transparent)]
    Params(#[from] SkinParamsError),
    #[error(transparent)]
    Color(#[from] ColorError),
    #[error(transparent)]
    Analysis(#[from] ParseError),
    #[error(transparent)]
    Mask(#[from] MaskError),
    #[error(transparent)]
    Serialize(#[from] serde_json::Error),
}

/// Scene data shared by all levels. The reader supplies pre-N15, linear Rec.2020
/// RGB in S coordinates. Its key identifies the entire N14 input, across levels.
#[derive(Clone, Copy)]
pub struct SkinInputs<'a> {
    pub frame: [u32; 2],
    pub input_key: CacheKey,
    pub analysis: Option<&'a FeatureAnalysis>,
    pub coords: &'a dyn CoordMap,
    pub read_rgb: &'a RegionReader<'a, [f32; 3]>,
    pub cancel: &'a CancellationToken,
}

#[derive(Clone, Copy)]
pub enum SkinTarget<'a> {
    Face(&'a Face),
    /// Resolved M01 mask (including inversion and opacity). Its key covers mask
    /// identity, shape, and alignment; its reader supplies alpha at any level.
    Brush {
        face: Option<&'a Face>,
        key: CacheKey,
        alpha: &'a RegionReader<'a, f32>,
    },
    /// An untargeted manual D&B layer. `skin_only` selects global A04 FaceSkin.
    WholeImage,
}

impl<'a> SkinTarget<'a> {
    fn face(self) -> Option<&'a Face> {
        match self {
            Self::Face(face) => Some(face),
            Self::Brush { face, .. } => face,
            Self::WholeImage => None,
        }
    }
}

/// One resolved document layer. The L0 window encloses the mask's support and
/// its 3σ_C margin in S, including when the visible preview is zoomed or cropped.
#[derive(Clone, Copy)]
pub struct SkinEdit<'a> {
    pub layer: &'a SkinLayer,
    pub target: SkinTarget<'a>,
    pub canonical_roi: Roi,
    pub opacity: u8,
    pub enabled: bool,
    pub automatic: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkinSkip {
    NoFace,
    FaceTooSmall,
    AiLowConfidence,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkinStatus {
    Inactive,
    Skipped(SkinSkip),
    Applied {
        scale_fallback: bool,
        low_confidence: bool,
    },
}

#[derive(Default)]
pub struct SkinNode {
    cache: Mutex<VecDeque<CachedBands>>,
}

pub struct PreparedSkin<'a> {
    source: SkinInputs<'a>,
    work: OklabWork,
    key: CacheKey,
    layers: Vec<PreparedLayer<'a>>,
    statuses: Vec<SkinStatus>,
}

pub struct SkinOutput {
    pub pixels: Vec<[f32; 3]>,
    /// Linear grayscale viewer data, with neutral 0.5 outside the smoothed skin.
    pub observation: Option<Vec<f32>>,
}

struct PreparedLayer<'a> {
    pass: Pass,
    target: SkinTarget<'a>,
    skin_only: bool,
    opacity: f32,
    width_l0: f32,
    bands: Arc<Bands>,
}

enum Pass {
    Smooth(SkinSmoothParams),
    Manual(DnbManualParams),
}

pub(super) struct Bands {
    pub(super) source: RenderRegion,
    pub(super) size: [u32; 2],
    pub(super) scale: f64,
    // Interleaved B1, B2, R and H_s.
    pub(super) data: Vec<[u16; 4]>,
    pub(super) sigma: [f32; 3],
}

impl SkinNode {
    /// Prepare the canonical bands from the input to each enabled layer.
    /// DEC-074 places manual D&B after smoothing, retaining document order
    /// within each kind. Call from the render worker; later renders only read
    /// the immutable snapshot and can share it across tiles.
    ///
    /// # Errors
    /// Invalid inputs, cancellation, or failure to read the source or masks.
    pub fn prepare<'a>(
        &self,
        source: SkinInputs<'a>,
        edits: &[SkinEdit<'a>],
    ) -> Result<PreparedSkin<'a>, SkinError> {
        let mut result = PreparedSkin {
            source,
            work: OklabWork::new()?,
            key: source.input_key,
            layers: Vec::new(),
            statuses: vec![SkinStatus::Inactive; edits.len()],
        };
        let mut ordered: Vec<_> = edits.iter().enumerate().collect();
        ordered.sort_by_key(|(_, edit)| matches!(edit.layer, SkinLayer::DnbManual(_)));
        for (i, edit) in ordered {
            result.statuses[i] = self.prepare_edit(&mut result, edit)?;
        }
        source.check_cancel()?;
        Ok(result)
    }

    #[allow(clippy::too_many_lines)]
    fn prepare_edit<'a>(
        &self,
        result: &mut PreparedSkin<'a>,
        edit: &SkinEdit<'a>,
    ) -> Result<SkinStatus, SkinError> {
        result.source.check_cancel()?;
        if !edit.enabled || edit.opacity == 0 {
            return Ok(SkinStatus::Inactive);
        }
        if edit.opacity > 100 {
            return Err(SkinParamsError::OutOfRange("opacity").into());
        }
        let (pass, skin_only) = match edit.layer {
            SkinLayer::SkinSmooth(None) => return Ok(SkinStatus::Inactive),
            SkinLayer::SkinSmooth(Some(params)) => {
                params.validate()?;
                let mut params = params.clone();
                if params.mode == SkinMode::Ai {
                    params.mode = SkinMode::Freqsep;
                }
                (Pass::Smooth(params), false)
            }
            SkinLayer::DnbManual(params) => {
                if params.strokes.is_empty() {
                    return Ok(SkinStatus::Inactive);
                }
                params.validate()?;
                let skin_only = params.skin_only;
                let mut params = params.clone();
                // Pass the resolved alpha (including layer opacity) to the M01 adapter.
                params.skin_only = true;
                (Pass::Manual(params), skin_only)
            }
        };
        let face = edit.target.face();
        if matches!(pass, Pass::Smooth(_)) && face.is_some_and(|f| f.face_w_px < 64.0) {
            return Ok(SkinStatus::Skipped(SkinSkip::FaceTooSmall));
        }
        if matches!(
            (edit.target, &pass),
            (SkinTarget::WholeImage, Pass::Smooth(_))
        ) {
            return Ok(SkinStatus::Skipped(SkinSkip::NoFace));
        }
        let mut low_confidence = false;
        if let SkinTarget::Face(face) = edit.target {
            let Some(plane) = result
                .source
                .analysis
                .and_then(|a| a.masks.plane(MaskClass::FaceSkin, Some(&face.face_id)))
            else {
                return Ok(SkinStatus::Skipped(SkinSkip::NoFace));
            };
            low_confidence = plane.low_confidence;
            if edit.automatic && low_confidence {
                return Ok(SkinStatus::Skipped(SkinSkip::AiLowConfidence));
            }
        }
        let width_l0 = face.map_or_else(
            || 0.2 * result.source.frame[0].min(result.source.frame[1]) as f32,
            native_width,
        );
        if !width_l0.is_finite() || width_l0 <= 0.0 {
            return Err(SkinError::Region);
        }
        let canonical = result.source.canonical_region(edit.canonical_roi)?;
        let default = SkinSmoothParams::default();
        let params = match &pass {
            Pass::Smooth(p) => p,
            Pass::Manual(_) => &default,
        };
        let key = band_key(result, edit.target, canonical, width_l0, params, skin_only);
        let bands = if let Some(cached) = self.cached(&key) {
            cached
        } else {
            let alpha = result.source.alpha(edit.target, skin_only, canonical)?;
            let rgb = result.render(canonical, false)?.pixels;
            let bands = Bands::prepare(&result.work, &rgb, alpha, canonical, width_l0, params)
                .map(Arc::new);
            result.source.check_cancel()?;
            let mut cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
            if !cache.iter().any(|(existing, _)| *existing == key) {
                cache.push_front((key, bands.clone()));
                cache.truncate(CACHE_ENTRIES);
            }
            bands
        };
        let Some(bands) = bands else {
            return Ok(SkinStatus::Skipped(SkinSkip::NoFace));
        };
        let mut hash = blake3::Hasher::new();
        hash.update(b"n15-r01-output");
        hash.update(&key.0);
        hash.update(&[edit.opacity]);
        match edit.layer {
            SkinLayer::SkinSmooth(params) => serde_json::to_writer(&mut hash, &(0, params))?,
            SkinLayer::DnbManual(params) => serde_json::to_writer(&mut hash, &(1, params))?,
        }
        result.key = CacheKey(*hash.finalize().as_bytes());
        result.layers.push(PreparedLayer {
            pass,
            target: edit.target,
            skin_only,
            opacity: f32::from(edit.opacity) / 100.0,
            width_l0,
            bands,
        });
        Ok(SkinStatus::Applied {
            scale_fallback: matches!(edit.target, SkinTarget::Brush { face: None, .. }),
            low_confidence,
        })
    }

    /// `Some(None)` is a cached ROI without skin support.
    #[allow(clippy::option_option)]
    fn cached(&self, key: &CacheKey) -> Option<Option<Arc<Bands>>> {
        let mut cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
        let index = cache.iter().position(|(cached, _)| cached == key)?;
        let entry = cache.remove(index)?;
        let bands = entry.1.clone();
        cache.push_front(entry);
        Some(bands)
    }
}

impl PreparedSkin<'_> {
    /// Statuses in the original document order.
    #[must_use]
    pub fn statuses(&self) -> &[SkinStatus] {
        &self.statuses
    }

    /// Identity of the edited image before choosing a level, ROI, or viewer overlay.
    #[must_use]
    pub fn key(&self) -> CacheKey {
        self.key
    }

    /// Render a destination tile. Each preceding layer is evaluated on the halo
    /// needed by the layers that follow it.
    ///
    /// # Errors
    /// Invalid region, failure to read source data or a mask, or cancellation.
    pub fn render(&self, region: RenderRegion, observe: bool) -> Result<SkinOutput, SkinError> {
        let frame = self.source.validate_region(region)?;
        let halo = self.layers.iter().fold(0u32, |halo, layer| {
            halo.saturating_add(layer.halo(region.level))
        });
        let padded = expand(region, frame, halo);
        let mut pixels = self.source.rgb(padded)?;
        let mut observation = observe.then(|| vec![0.5; area(padded)]);
        for layer in &self.layers {
            self.source.check_cancel()?;
            let bounds = project(layer.bands.source, padded.level, frame);
            let Some(window) = intersect(padded, bounds) else {
                continue;
            };
            let mut tile = crop(&pixels, padded, window);
            let alpha = self.source.alpha(layer.target, layer.skin_only, window)?;
            layer.apply(
                &self.work,
                self.source.coords,
                &mut tile,
                alpha,
                window,
                observation
                    .as_mut()
                    .map(|data| (data.as_mut_slice(), padded)),
            )?;
            for (src, row) in tile
                .chunks_exact(window.w as usize)
                .zip(rows(padded, window))
            {
                pixels[row].copy_from_slice(src);
            }
        }
        self.source.check_cancel()?;
        if halo == 0 {
            return Ok(SkinOutput {
                pixels,
                observation,
            });
        }
        Ok(SkinOutput {
            pixels: crop(&pixels, padded, region),
            observation: observation.map(|values| crop(&values, padded, region)),
        })
    }

    /// Measure the before/after R01 stack at the M03 face's measurement scale.
    /// `roi_l0` encloses the face in S, independent of the current viewport.
    ///
    /// # Errors
    /// Invalid ROI, missing pixels at the measurement level, mask errors, or cancellation.
    pub fn measure_face(&self, face: &Face, roi_l0: Roi) -> Result<Option<SkinMetrics>, SkinError> {
        let width = native_width(face);
        if !width.is_finite() || width <= 0.0 {
            return Err(SkinError::Region);
        }
        let level = measurement_level(width).min(u32::from(MAX_LEVEL)) as u8;
        let r = self.source.region_at(roi_l0, level)?;
        let alpha = self.source.alpha(SkinTarget::Face(face), false, r)?;
        if alpha.iter().all(|&a| a == 0.0) {
            return Ok(None);
        }
        let before = self.source.rgb(r)?;
        let after = self.render(r, false)?.pixels;
        let mut landmarks = [[0.0; 2]; LANDMARK_COUNT];
        let mut all_mapped = face.landmarks.is_some();
        if let Some(points) = &face.landmarks {
            for (out, p) in landmarks.iter_mut().zip(points.iter()) {
                if let Some([x, y]) = self.source.coords.o_to_s_l0([p.x, p.y]) {
                    let k = 2f64.powi(-i32::from(level));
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
                face_skin: &alpha,
                landmarks: &landmarks,
                face_width: width * level_scale(level),
            },
        )?;
        if !all_mapped {
            metrics.trs = 1.0;
            metrics.trs_reliable = false;
        }
        self.fill_smoothing(face.face_id, &mut metrics);
        self.source.check_cancel()?;
        Ok(Some(metrics))
    }

    /// Writes the mode and strength of the last `skin_smooth` layer of the face.
    pub fn fill_smoothing(&self, face_id: FaceId, metrics: &mut SkinMetrics) {
        for layer in self.layers.iter().rev() {
            if let Pass::Smooth(p) = &layer.pass
                && layer.target.face().is_some_and(|f| f.face_id == face_id)
            {
                metrics.mode = Some(p.mode);
                metrics.smoothing_pct = p.amount;
                metrics.level_effective = LEVEL_CAP
                    .iter()
                    .position(|&cap| p.amount <= cap)
                    .unwrap_or(LEVEL_CAP.len() - 1) as u8;
                break;
            }
        }
    }
}

impl SkinInputs<'_> {
    pub(super) fn check_cancel(self) -> Result<(), SkinError> {
        if self.cancel.is_cancelled() {
            return Err(SkinError::Cancelled);
        }
        Ok(())
    }

    pub(super) fn validate_region(self, r: RenderRegion) -> Result<[u32; 2], SkinError> {
        if r.level > MAX_LEVEL || r.w == 0 || r.h == 0 {
            return Err(SkinError::Region);
        }
        let frame = self.frame.map(|n| n.div_ceil(1 << r.level));
        if r.x.saturating_add(r.w) > frame[0]
            || r.y.saturating_add(r.h) > frame[1]
            || r.w > frame[0].saturating_sub(r.x)
            || r.h > frame[1].saturating_sub(r.y)
        {
            return Err(SkinError::Region);
        }
        Ok(frame)
    }

    pub(super) fn canonical_region(self, roi: Roi) -> Result<RenderRegion, SkinError> {
        // Use the coarsest source that still has at least 1024 samples along
        // the long edge, or L0 when even that is below 1024.
        let longest = roi.w.max(roi.h);
        let level = (0..=MAX_LEVEL)
            .rev()
            .find(|&l| longest >> l >= 1024)
            .unwrap_or(0);
        self.region_at(roi, level)
    }

    fn region_at(self, roi: Roi, level: u8) -> Result<RenderRegion, SkinError> {
        let l0 = RenderRegion {
            level: 0,
            x: roi.x,
            y: roi.y,
            w: roi.w,
            h: roi.h,
        };
        self.validate_region(l0)?;
        Ok(project(
            l0,
            level,
            self.frame.map(|n| n.div_ceil(1 << level)),
        ))
    }

    pub(super) fn rgb(self, region: RenderRegion) -> Result<Vec<[f32; 3]>, SkinError> {
        self.check_cancel()?;
        let pixels = (self.read_rgb)(region)?;
        if pixels.len() != area(region) {
            return Err(SkinError::Region);
        }
        Ok(pixels)
    }

    fn ai_alpha(self, face: Option<&FaceId>, r: RenderRegion) -> Result<Vec<f32>, SkinError> {
        let Some(analysis) = self.analysis else {
            return Ok(vec![0.0; area(r)]);
        };
        let plane = analysis.mask_at(MaskClass::FaceSkin, face, r, self.cancel);
        self.check_cancel()?;
        let (_, plane) = plane?;
        Ok(plane.into_iter().map(|v| f32::from(v) / 255.0).collect())
    }

    pub(super) fn alpha(
        self,
        target: SkinTarget<'_>,
        skin_only: bool,
        r: RenderRegion,
    ) -> Result<Vec<f32>, SkinError> {
        let mut alpha = match target {
            SkinTarget::Face(face) => self.ai_alpha(Some(&face.face_id), r)?,
            SkinTarget::WholeImage if skin_only => self.ai_alpha(None, r)?,
            SkinTarget::WholeImage => vec![1.0; area(r)],
            SkinTarget::Brush { alpha, .. } => alpha(r)?,
        };
        if alpha.len() != area(r) {
            return Err(SkinError::Region);
        }
        if let SkinTarget::Brush { face, .. } = target
            && (skin_only
                || face.is_some() && self.analysis.is_none_or(|a| a.masks.face_owner.is_none()))
        {
            let skin = self.ai_alpha(face.map(|f| &f.face_id), r)?;
            for (a, s) in alpha.iter_mut().zip(skin) {
                *a *= s;
            }
        }
        if let Some(face) = target.face()
            && let Some(analysis) = self.analysis
            && analysis.masks.face_owner.is_some()
        {
            restrict_owner(&mut alpha, analysis, face.face_id, r)?;
        }
        for a in &mut alpha {
            *a = if a.is_finite() {
                a.clamp(0.0, 1.0)
            } else {
                0.0
            };
        }
        self.check_cancel()?;
        Ok(alpha)
    }
}

fn restrict_owner(
    alpha: &mut [f32],
    analysis: &FeatureAnalysis,
    id: FaceId,
    r: RenderRegion,
) -> Result<(), SkinError> {
    let Some(owner) = &analysis.masks.face_owner else {
        return Ok(());
    };
    let Some(index) = analysis
        .masks
        .faces
        .iter()
        .position(|f| f.face_id == id)
        .and_then(|i| u8::try_from(i).ok())
        .filter(|&i| i < u8::MAX)
    else {
        alpha.fill(0.0);
        return Ok(());
    };
    let [[a, b, tx], [c, d, ty]] = owner.to_analysis.m.map(|row| row.map(f64::from));
    let det = a * d - b * c;
    if det == 0.0 || !det.is_finite() || owner.data.len() != owner.w as usize * owner.h as usize {
        return Err(SkinError::Region);
    }
    for (weight, [x, y]) in alpha.iter_mut().zip(positions(r)) {
        if *weight <= 0.0 {
            continue;
        }
        let [u, v] = analysis
            .coords
            .s_to_o(r.level, [x as f32 + 0.5, y as f32 + 0.5]);
        let (u, v) = (f64::from(u) - tx, f64::from(v) - ty);
        // Integer texel edges at n, sample nearest to the centre at n + 0.5.
        let sx = (d * u - b * v) / det;
        let sy = (a * v - c * u) / det;
        if !(0.0..f64::from(owner.w)).contains(&sx)
            || !(0.0..f64::from(owner.h)).contains(&sy)
            || owner.data[sy as usize * owner.w as usize + sx as usize] != index
        {
            *weight = 0.0;
        }
    }
    Ok(())
}

impl PreparedLayer<'_> {
    fn halo(&self, level: u8) -> u32 {
        match self.pass {
            Pass::Smooth(_) => (3.0 * f64::from(self.fine_sigma(level))).ceil() as u32,
            Pass::Manual(_) => 0,
        }
    }

    fn fine_sigma(&self, level: u8) -> f32 {
        FINE_SIGMA * (self.width_l0 * level_scale(level))
    }

    fn apply(
        &self,
        work: &OklabWork,
        coords: &dyn CoordMap,
        pixels: &mut [[f32; 3]],
        mut alpha: Vec<f32>,
        r: RenderRegion,
        observation: Option<(&mut [f32], RenderRegion)>,
    ) -> Result<(), SkinError> {
        let position = |i: usize| {
            [
                r.x + (i % r.w as usize) as u32,
                r.y + (i / r.w as usize) as u32,
            ]
        };
        let sample = |i| self.bands.sample(r.level, position(i));
        if let Pass::Manual(p) = &self.pass {
            for a in &mut alpha {
                *a *= self.opacity;
            }
            let b1: Vec<_> = (0..pixels.len()).map(|i| sample(i)[0]).collect();
            apply_manual(work, pixels, &b1, Some(&alpha), p, r, coords)?;
            return Ok(());
        }

        let Pass::Smooth(p) = &self.pass else {
            return Ok(());
        };
        if p.amount == 0 && p.dnb == 0 && observation.is_none() {
            return Ok(());
        }
        let (luma, support) = lightness(work, pixels, &mut alpha);
        if !support.iter().any(|&s| s > 0.0) {
            return Ok(());
        }
        let b0 = fine_gaussian(&luma, &support, r.w, r.h, self.fine_sigma(r.level));
        let [sigma_t, sigma_m, sigma_d] = self.bands.sigma;
        if let Some((output, padded)) = observation {
            for (local, row) in rows(padded, r).enumerate() {
                for (col, dst) in output[row].iter_mut().enumerate() {
                    let i = local * r.w as usize + col;
                    if support[i] > 0.0 {
                        *dst = observe_view(b0[i], sample(i)[2], sigma_d, alpha[i]);
                    }
                }
            }
        }
        for (a, s) in alpha.iter_mut().zip(support) {
            *a = if s > 0.0 { *a * self.opacity } else { 0.0 };
        }
        apply_delta(work, pixels, &alpha, |i| {
            let [b1, b2, _, hs] = sample(i);
            let pore = luma[i] - b0[i];
            let fine = b0[i] - b1;
            let dnb = dnb_delta(hs, b1, p.dnb);
            match p.mode {
                SkinMode::Highpass => {
                    highpass_band_deltas(pore, fine, sigma_t, p.amount, p.texture)
                        .into_iter()
                        .sum::<f32>()
                        + dnb
                }
                SkinMode::Freqsep | SkinMode::Ai => {
                    freqsep_band_deltas([pore, fine, b1 - b2], [sigma_t, sigma_m], p)
                        .into_iter()
                        .sum::<f32>()
                        + dnb
                }
                SkinMode::NeutralGray => neutral_gray_deltas(pore, hs, b1, p).into_iter().sum(),
            }
        });
        Ok(())
    }
}

impl Bands {
    fn prepare(
        work: &OklabWork,
        pixels: &[[f32; 3]],
        mut alpha: Vec<f32>,
        input: RenderRegion,
        width_l0: f32,
        p: &SkinSmoothParams,
    ) -> Option<Self> {
        let (luma, support) = lightness(work, pixels, &mut alpha);
        let width = width_l0 * level_scale(input.level);
        let roi = prepare_roi(&luma, &support, input.w, input.h, width)?;
        let [w, h] = [roi.width, roi.height];
        let coarse = |sigma| normalized_gaussian(&roi.luminance, &roi.support, w, h, sigma);
        let b0 = fine_gaussian(
            &roi.luminance,
            &roi.support,
            w,
            h,
            FINE_SIGMA * roi.face_width,
        );
        let b1 = coarse(0.016 * roi.face_width * effective_radius(p));
        let b2 = coarse(0.08 * roi.face_width);
        let sigma = |a: &[f32], b: &[f32]| {
            let residual: Vec<_> = a.iter().zip(b).map(|(a, b)| a - b).collect();
            robust_sigma(&residual, &roi.support)
        };

        // Alpha shares the canonical pixel footprint with the normalized bands.
        for (a, &s) in alpha.iter_mut().zip(&support) {
            if s == 0.0 {
                *a = 0.0;
            }
        }
        let mut canonical_alpha = Vec::with_capacity(roi.luminance.len());
        for y in 0..h {
            let top = f64::from(y) / roi.scale;
            let bottom = (f64::from(y + 1) / roi.scale).min(f64::from(roi.source_height));
            for x in 0..w {
                let left = f64::from(x) / roi.scale;
                let right = (f64::from(x + 1) / roi.scale).min(f64::from(roi.source_width));
                let mut sum = 0.0;
                for sy in top as u32..bottom.ceil() as u32 {
                    let dy = bottom.min(f64::from(sy + 1)) - top.max(f64::from(sy));
                    let row = (roi.y + sy) as usize * input.w as usize + roi.x as usize;
                    for sx in left as u32..right.ceil() as u32 {
                        let dx = right.min(f64::from(sx + 1)) - left.max(f64::from(sx));
                        sum += f64::from(alpha[row + sx as usize]) * dx * dy;
                    }
                }
                canonical_alpha.push((sum / ((bottom - top) * (right - left))) as f32);
            }
        }
        let dnb = prepare_dnb(
            &roi.luminance,
            &b0,
            &roi.support,
            &canonical_alpha,
            [w, h],
            roi.face_width,
            p,
        );
        let sigma = [sigma(&b0, &b1), sigma(&b1, &b2), dnb.sigma_d];
        let data = b1
            .into_iter()
            .zip(b2)
            .zip(dnb.reference)
            .zip(dnb.smoothed)
            .map(|(((b1, b2), reference), hs)| [b1, b2, reference, hs].map(pack_f16))
            .collect();
        Some(Self {
            source: RenderRegion {
                x: input.x + roi.x,
                y: input.y + roi.y,
                w: roi.source_width,
                h: roi.source_height,
                ..input
            },
            size: [w, h],
            scale: roi.scale,
            data,
            sigma,
        })
    }

    pub(super) fn sample(&self, level: u8, at: [u32; 2]) -> [f32; 4] {
        let step = 2f64.powi(i32::from(level) - i32::from(self.source.level));
        let position = |i: usize, origin: u32| {
            (((f64::from(at[i]) + 0.5) * step - f64::from(origin)) * self.scale - 0.5)
                .clamp(0.0, f64::from(self.size[i] - 1))
        };
        let (x, y) = (position(0, self.source.x), position(1, self.source.y));
        let stride = self.size[0] as usize;
        let (left, top) = (x as usize, y as usize);
        let right = (left + 1).min(stride - 1);
        let bottom = (top + 1).min(self.size[1] as usize - 1);
        let at = |x: usize, y: usize| self.data[y * stride + x].map(unpack_f16);
        let [tl, tr, bl, br] = [
            at(left, top),
            at(right, top),
            at(left, bottom),
            at(right, bottom),
        ];
        let (dx, dy) = (x.fract() as f32, y.fract() as f32);
        let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
        std::array::from_fn(|i| lerp(lerp(tl[i], tr[i], dx), lerp(bl[i], br[i], dx), dy))
    }
}

fn band_key(
    input: &PreparedSkin<'_>,
    target: SkinTarget<'_>,
    r: RenderRegion,
    width_l0: f32,
    p: &SkinSmoothParams,
    skin_only: bool,
) -> CacheKey {
    let mut hash = blake3::Hasher::new();
    hash.update(b"n15-r01-bands");
    hash.update(&IMPL_VERSION.to_le_bytes());
    hash.update(&input.key.0);
    if let Some(analysis) = input.source.analysis {
        hash.update(&[1]);
        hash.update(&analysis.key);
    } else {
        hash.update(&[0]);
    }
    hash.update(&[
        r.level,
        p.dnb_scale as u8,
        p.dnb_burn,
        p.dnb_contour,
        u8::from(skin_only),
    ]);
    for n in [
        r.x,
        r.y,
        r.w,
        r.h,
        input.source.frame[0],
        input.source.frame[1],
        width_l0.to_bits(),
        effective_radius(p).to_bits(),
    ] {
        hash.update(&n.to_le_bytes());
    }
    match target {
        SkinTarget::Face(_) => hash.update(&[0]),
        SkinTarget::Brush { key, .. } => hash.update(&[1]).update(&key.0),
        SkinTarget::WholeImage => hash.update(&[2]),
    };
    if let Some(face) = target.face() {
        hash.update(&face.face_id.0.to_le_bytes());
    }
    CacheKey(*hash.finalize().as_bytes())
}

fn lightness(work: &OklabWork, rgb: &[[f32; 3]], alpha: &mut [f32]) -> (Vec<f32>, Vec<f32>) {
    rgb.iter()
        .zip(alpha)
        .map(|(px, a)| {
            if !px.iter().all(|v| v.is_finite()) {
                *a = 0.0;
            }
            let s = smoothstep(0.3, 0.7, *a);
            let l = if s > 0.0 {
                work.from_work(px.map(f64::from))[0] as f32
            } else {
                0.0
            };
            (l, s)
        })
        .unzip()
}

fn effective_radius(p: &SkinSmoothParams) -> f32 {
    match p.mode {
        SkinMode::Freqsep | SkinMode::Ai => p.fs_radius,
        SkinMode::Highpass | SkinMode::NeutralGray => 1.0,
    }
}

/// L0 ROI in S coordinates enclosing `face.bbox` plus the 3σ_C margin (`0.24 * W_f`),
/// clamped to `frame`. Falls back to the full frame if any corner has no S projection.
#[must_use]
pub fn face_canonical_roi(face: &Face, coords: &dyn CoordMap, frame: [u32; 2]) -> Roi {
    let full = Roi {
        x: 0,
        y: 0,
        w: frame[0],
        h: frame[1],
    };
    if frame[0] == 0 || frame[1] == 0 {
        return full;
    }
    let b = face.bbox;
    let corners = [
        [b.x, b.y],
        [b.x + b.w, b.y],
        [b.x, b.y + b.h],
        [b.x + b.w, b.y + b.h],
    ];
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for corner in corners {
        let Some([sx, sy]) = coords.o_to_s_l0(corner) else {
            return full;
        };
        if !sx.is_finite() || !sy.is_finite() {
            return full;
        }
        min_x = min_x.min(sx);
        min_y = min_y.min(sy);
        max_x = max_x.max(sx);
        max_y = max_y.max(sy);
    }
    let margin = (0.24 * f64::from(native_width(face))).ceil().max(16.0);
    let x0 = (min_x - margin).floor().max(0.0) as u32;
    let y0 = (min_y - margin).floor().max(0.0) as u32;
    let x1 = (max_x + margin).ceil().min(f64::from(frame[0])) as u32;
    let y1 = (max_y + margin).ceil().min(f64::from(frame[1])) as u32;
    if x1 <= x0 || y1 <= y0 {
        return full;
    }
    Roi {
        x: x0,
        y: y0,
        w: x1 - x0,
        h: y1 - y0,
    }
}

pub(super) fn native_width(face: &Face) -> f32 {
    if face.pose.yaw_deg.abs() > 30.0 {
        face.face_w_px.max(0.75 * face.face_h_px)
    } else {
        face.face_w_px
    }
}

pub(super) fn level_scale(level: u8) -> f32 {
    2f32.powi(-i32::from(level))
}

pub(super) fn pack_f16(v: f32) -> u16 {
    // Shift the exponent bias and round the 13 discarded bits to nearest even.
    let bits = (v.abs().min(65504.0) * 2f32.powi(-112)).to_bits();
    let round = 0x0fff + ((bits >> 13) & 1);
    ((bits + round) >> 13) as u16 | ((v.to_bits() >> 16) as u16 & 0x8000)
}

fn unpack_f16(bits: u16) -> f32 {
    let magnitude = u32::from(bits & 0x7fff) << 13;
    let sign = u32::from(bits & 0x8000) << 16;
    f32::from_bits(sign | magnitude) * 2f32.powi(112)
}

fn area(r: RenderRegion) -> usize {
    r.w as usize * r.h as usize
}

fn positions(r: RenderRegion) -> impl Iterator<Item = [u32; 2]> {
    (r.y..r.y + r.h).flat_map(move |y| (r.x..r.x + r.w).map(move |x| [x, y]))
}

pub(super) fn rows(
    outer: RenderRegion,
    inner: RenderRegion,
) -> impl Iterator<Item = std::ops::Range<usize>> {
    (inner.y - outer.y..inner.y - outer.y + inner.h).map(move |y| {
        let start = y as usize * outer.w as usize + (inner.x - outer.x) as usize;
        start..start + inner.w as usize
    })
}

pub(super) fn crop<T: Copy>(data: &[T], outer: RenderRegion, inner: RenderRegion) -> Vec<T> {
    rows(outer, inner)
        .flat_map(|row| data[row].iter().copied())
        .collect()
}

pub(super) fn project(r: RenderRegion, level: u8, [w, h]: [u32; 2]) -> RenderRegion {
    let from = 1u64 << r.level;
    let to = 1u64 << level;
    let start = |v| (u64::from(v) * from / to) as u32;
    let end = |v, limit| (u64::from(v) * from).div_ceil(to).min(u64::from(limit)) as u32;
    let (x, y) = (start(r.x), start(r.y));
    RenderRegion {
        level,
        x,
        y,
        w: end(r.x + r.w, w) - x,
        h: end(r.y + r.h, h) - y,
    }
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

pub(super) fn intersect(a: RenderRegion, b: RenderRegion) -> Option<RenderRegion> {
    let (x, y) = (a.x.max(b.x), a.y.max(b.y));
    let right = (a.x + a.w).min(b.x + b.w);
    let bottom = (a.y + a.h).min(b.y + b.h);
    (right > x && bottom > y).then(|| RenderRegion {
        x,
        y,
        w: right - x,
        h: bottom - y,
        ..a
    })
}
