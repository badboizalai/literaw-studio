//! Source statistics for the shared preview/export preparation (SPEC-R04 §2).
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]

use std::thread::ScopedJoinHandle;

use literaw_ai::face::FaceId;
use literaw_color::{ColorError, measure::Mt0, oklab::OklabWork};

use super::{
    FeatureMasks, FeatureStats, RegionStats,
    caps::{
        IRIS_CONTRAST_KEEP, IRIS_DL_MAX_OK, SCLERA_C_FLOOR_ABS, SCLERA_C_FLOOR_REL,
        SCLERA_DL_MAX_OK, SCLERA_L_MAX_OK, soft_clip,
    },
    vessel::{frangi_vesselness, vesselness_to_bits},
};
use crate::skin::gauss::normalized_gaussian;

const BINS: usize = 4096;
const MAX_ROI_EDGE: u32 = 512;

/// Identifies the pre-slider input for reuse across preview and export.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FeatureStatsKey {
    /// A04 mask cache key.
    pub mask: [u8; 32],
    /// M03 face in this analysis.
    pub face_id: FaceId,
    /// Image key immediately before R04, including the canonical source level and crop.
    pub input: [u8; 32],
    /// Preparation implementation version.
    pub impl_version: u32,
}

/// Mapping of a reduced, row-major ROI plane back to the input crop.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct FeatureRoi {
    /// Top-left pixel of the source rectangle.
    pub origin: [u32; 2],
    /// Width and height of the source rectangle.
    pub source_size: [u32; 2],
    /// Width and height after area resampling.
    pub size: [u32; 2],
}

impl FeatureRoi {
    fn iod(self, source_iod: f32) -> f32 {
        let longest = |size: [u32; 2]| size[0].max(size[1]) as f32;
        source_iod * (longest(self.size) / longest(self.source_size))
    }
}

/// Reusable per-face preparation. The caller owns its session cache.
#[derive(Clone)]
pub struct PreparedFeatures {
    /// Cache identity.
    pub key: FeatureStatsKey,
    /// Statistics, candidate iris LUT, and the f16 vesselness plane.
    pub stats: FeatureStats,
    /// Position and dimensions of the vesselness plane, when an eye ROI exists.
    pub eye_roi: Option<FeatureRoi>,
    /// Position and dimensions of the grid used for mouth statistics.
    pub mouth_roi: Option<FeatureRoi>,
    /// Catchlight threshold on the union of the eye masks.
    pub eye_p97_l: Option<f32>,
}

/// Invalid input for the R04 preparation.
#[derive(Debug, thiserror::Error)]
pub enum PrepareError {
    /// A nonempty input plane has the wrong size.
    #[error("feature plane size does not match source dimensions")]
    PlaneSize,
    /// Interocular distance must be finite and positive.
    #[error("invalid interocular distance")]
    InterocularDistance,
    /// Working-space conversion could not be initialized.
    #[error(transparent)]
    Color(#[from] ColorError),
}

/// Prepares one face from the canonical pre-R04 Oklab crop and its aligned A04 masks.
///
/// Pass the unions of the left/right planes for `eye`, `sclera` and `iris`, and the
/// union of the upper/lower planes for `lips`. An empty slice means the mask is
/// absent. M03's `lips_outer` points and IOD are in source crop pixels.
///
/// # Errors
/// Returns an error for invalid dimensions, IOD, or working-space initialization.
pub fn prepare(
    key: FeatureStatsKey,
    lab: &[[f32; 3]],
    size: [u32; 2],
    masks: FeatureMasks<'_>,
    lips_outer: &[[f32; 2]],
    iod_px: f32,
) -> Result<PreparedFeatures, PrepareError> {
    let len = (size[0] as usize).checked_mul(size[1] as usize);
    let planes = [
        masks.eye,
        masks.sclera,
        masks.iris,
        masks.teeth,
        masks.mouth_inner,
        masks.lips,
    ];
    if len != Some(lab.len()) || planes.iter().any(|p| !p.is_empty() && p.len() != lab.len()) {
        return Err(PrepareError::PlaneSize);
    }
    if !iod_px.is_finite() || iod_px <= 0.0 {
        return Err(PrepareError::InterocularDistance);
    }
    let eye_points = masks
        .eye
        .iter()
        .enumerate()
        .filter(|&(_, a)| *a > 0.0)
        .flat_map(|(i, _)| {
            let w = size[0] as usize;
            let x = (i % w) as f64;
            let y = (i / w) as f64;
            [[x, y], [x + 1.0, y + 1.0]]
        });
    let eye_roi = padded_roi(eye_points, size, 0.3 * iod_px);
    let mouth_points = lips_outer.iter().map(|p| p.map(f64::from));
    let mouth_roi = padded_roi(mouth_points, size, 0.2 * iod_px);
    let mut result = PreparedFeatures {
        key,
        eye_roi,
        mouth_roi,
        eye_p97_l: None,
        stats: FeatureStats {
            face_id: format!("{:016x}", key.face_id.0),
            iod_px,
            sclera: None,
            iris: None,
            teeth: None,
            lips: None,
            iris_lambda_lut: [0.0; 101],
            vesselness: Vec::new(),
        },
    };
    // Independent pure stages: the thread schedule cannot change the output.
    std::thread::scope(|scope| {
        let mouth = mouth_roi.map(|roi| {
            scope.spawn(move || {
                let iod = roi.iod(iod_px);
                let (pixels, [teeth, lips]) =
                    resample(lab, size[0], [masks.teeth, masks.lips], roi);
                [teeth, lips].map(|alpha| measure_region(&pixels, &alpha, roi, iod))
            })
        });
        if let Some(roi) = eye_roi {
            let [w, h] = roi.size;
            let iod = roi.iod(iod_px);
            let (pixels, [eye, sclera, iris]) =
                resample(lab, size[0], [masks.eye, masks.sclera, masks.iris], roi);
            let redness: Vec<_> = pixels.iter().map(|p| p[1]).collect();
            let vesselness =
                scope.spawn(move || frangi_vesselness(&redness, w, h, &[0.012 * iod, 0.025 * iod]));
            let l_hist = Histogram::new(supported(&pixels, &eye).map(|p| f64::from(p[0])));
            result.eye_p97_l = l_hist.as_ref().map(|hist| hist.percentile(97) as f32);
            result.stats.sclera = measure_region(&pixels, &sclera, roi, iod);
            result.stats.iris = measure_region(&pixels, &iris, roi, iod);
            if let (Some(sclera_stats), Some(eye_hist), Some(_)) =
                (result.stats.sclera, l_hist, result.stats.iris)
            {
                let lightness = LabLightness {
                    oklab: OklabWork::new()?,
                    mt: Mt0::new()?,
                };
                let p97 = eye_hist.percentile(97) as f32;
                result.stats.iris_lambda_lut = iris_lut(
                    &lightness,
                    supported(&pixels, &sclera),
                    supported(&pixels, &iris),
                    sclera_stats.c_med,
                    |l| l > p97 || (l >= p97 && eye_hist.percentile(97) > eye_hist.median()),
                );
            }
            result.stats.vesselness = join(vesselness)
                .into_iter()
                .map(vesselness_to_bits)
                .collect();
        }
        if let Some(mouth) = mouth {
            [result.stats.teeth, result.stats.lips] = join(mouth);
        }
        Ok(result)
    })
}

pub(super) fn join<T>(handle: ScopedJoinHandle<'_, T>) -> T {
    handle
        .join()
        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}

fn padded_roi(
    points: impl Iterator<Item = [f64; 2]>,
    frame: [u32; 2],
    pad: f32,
) -> Option<FeatureRoi> {
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for p in points.filter(|p| p.iter().all(|x| x.is_finite())) {
        for i in 0..2 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i]);
        }
    }
    if (0..2).any(|i| lo[i] >= hi[i]) {
        return None;
    }
    let origin = std::array::from_fn(|i| {
        (lo[i] - f64::from(pad))
            .floor()
            .clamp(0.0, f64::from(frame[i])) as u32
    });
    let source_size = std::array::from_fn(|i| {
        let end = (hi[i] + f64::from(pad))
            .ceil()
            .clamp(0.0, f64::from(frame[i])) as u32;
        end - origin[i]
    });
    if source_size.contains(&0) {
        return None;
    }
    let longest = u64::from(source_size[0].max(source_size[1]));
    let size = source_size.map(|edge| {
        (u64::from(edge) * longest.min(u64::from(MAX_ROI_EDGE))).div_ceil(longest) as u32
    });
    Some(FeatureRoi {
        origin,
        source_size,
        size,
    })
}

fn resample<const N: usize>(
    lab: &[[f32; 3]],
    stride: u32,
    masks: [&[f32]; N],
    roi: FeatureRoi,
) -> (Vec<[f32; 3]>, [Vec<f32>; N]) {
    let [w, h] = roi.size;
    let len = (w * h) as usize;
    let mut pixels = Vec::with_capacity(len);
    let mut alphas: [Vec<f32>; N] = masks.map(|_| Vec::with_capacity(len));
    let step = |i| f64::from(roi.source_size[i]) / f64::from(roi.size[i]);
    let sx = step(0);
    let sy = step(1);
    let norm = 1.0 / (sx * sy);
    let bounds = |i: u32, start: usize, step: f64| {
        let x: f64 = f64::from(i) * step;
        let y = ((f64::from(i) + 1.0) * step).min(f64::from(roi.source_size[start]));
        (x, y)
    };
    for y in 0..h {
        let (top, bottom) = bounds(y, 1, sy);
        for x in 0..w {
            let (left, right) = bounds(x, 0, sx);
            let mut sum = [0.0; 3];
            let mut coverage = [0.0; N];
            for iy in top.floor() as u32..bottom.ceil() as u32 {
                let wy = bottom.min(f64::from(iy + 1)) - top.max(f64::from(iy));
                let row = (roi.origin[1] + iy) as usize * stride as usize;
                for ix in left.floor() as u32..right.ceil() as u32 {
                    let weight = wy * (right.min(f64::from(ix + 1)) - left.max(f64::from(ix)));
                    let i = row + (roi.origin[0] + ix) as usize;
                    for (dst, sample) in sum.iter_mut().zip(lab[i]) {
                        *dst += weight * f64::from(sample);
                    }
                    for (dst, plane) in coverage.iter_mut().zip(masks) {
                        let alpha = plane.get(i).copied().unwrap_or(0.0);
                        if alpha.is_finite() {
                            *dst += weight * f64::from(alpha.clamp(0.0, 1.0));
                        }
                    }
                }
            }
            pixels.push(sum.map(|v| (v * norm) as f32));
            for (plane, alpha) in alphas.iter_mut().zip(coverage) {
                plane.push((alpha * norm) as f32);
            }
        }
    }
    (pixels, alphas)
}

fn supported<'a>(
    pixels: &'a [[f32; 3]],
    alpha: &'a [f32],
) -> impl Iterator<Item = [f32; 3]> + Clone + 'a {
    pixels
        .iter()
        .zip(alpha)
        .filter_map(|(&p, &a)| (a >= 0.5 && p.iter().all(|x| x.is_finite())).then_some(p))
}

fn measure_region(
    pixels: &[[f32; 3]],
    alpha: &[f32],
    roi: FeatureRoi,
    iod: f32,
) -> Option<RegionStats> {
    let samples = supported(pixels, alpha);
    let l = Histogram::new(samples.clone().map(|p| f64::from(p[0])))?;
    let a = Histogram::new(samples.clone().map(|p| f64::from(p[1])))?;
    let a_med = a.median();
    let b_med = Histogram::new(samples.clone().map(|p| f64::from(p[2])))?.median();
    let c_med = Histogram::new(
        samples
            .clone()
            .map(|p| f64::from(p[1]).hypot(f64::from(p[2]))),
    )?
    .median();
    let spread_a = Histogram::new(samples.map(|p| (f64::from(p[1]) - a_med).abs()))?.median();
    let [w, h] = roi.size;
    let l_plane: Vec<_> = pixels.iter().map(|p| p[0]).collect();
    let support: Vec<_> = l_plane
        .iter()
        .zip(alpha)
        .map(|(l, &a)| if l.is_finite() { a } else { 0.0 })
        .collect();
    let blurred = normalized_gaussian(&l_plane, &support, w, h, 0.1 * iod);
    let residual = l_plane
        .iter()
        .zip(&blurred)
        .zip(&support)
        .filter_map(|((&l, &local), &a)| {
            (a >= 0.5 && local.is_finite()).then_some(f64::from(l) - f64::from(local))
        });
    let sigma_d = Histogram::new(residual.clone()).map_or(0.0, |d| {
        let med = d.median();
        1.4826 * Histogram::new(residual.map(|v| (v - med).abs())).map_or(0.0, |h| h.median())
    });
    let scale_area = |i: usize| f64::from(roi.source_size[i]) / f64::from(roi.size[i]);
    let coverage = alpha.iter().copied().map(f64::from).sum::<f64>();
    Some(RegionStats {
        l_med: l.median() as f32,
        a_med: a_med as f32,
        b_med: b_med as f32,
        c_med: c_med as f32,
        sigma_a: (1.4826 * spread_a) as f32,
        sigma_d: sigma_d as f32,
        p97_l: l.percentile(97) as f32,
        area_px: (coverage * scale_area(0) * scale_area(1)) as f32,
    })
}

struct LabLightness {
    oklab: OklabWork,
    mt: Mt0,
}

impl LabLightness {
    fn measure(&self, lab: [f32; 3]) -> f64 {
        self.mt
            .mt1(self.oklab.to_work(lab.map(f64::from)).map(|x| x as f32))[0]
    }

    fn median_samples(&self, pixels: impl Iterator<Item = [f32; 3]>) -> Option<[[f32; 3]; 2]> {
        let samples: Vec<_> = pixels
            .map(|p| (self.measure(p), p))
            .filter(|(l, _)| l.is_finite())
            .collect();
        let histogram = Histogram::new(samples.iter().map(|&(l, _)| l))?;
        // Simulate the central ranks in the L* histogram. Use a real Oklab
        // representative in each median bin to carry chroma through MT-1.
        Some(histogram.median_bins().map(|bin| {
            let center = histogram.center(bin);
            samples
                .iter()
                .min_by(|(l, _), (r, _)| (l - center).abs().total_cmp(&(r - center).abs()))
                .map_or([0.0; 3], |&(_, p)| p)
        }))
    }
}

fn iris_lut(
    lightness: &LabLightness,
    sclera: impl Iterator<Item = [f32; 3]>,
    iris: impl Iterator<Item = [f32; 3]>,
    sclera_chroma: f32,
    catchlight: impl Fn(f32) -> bool,
) -> [f32; 101] {
    let (Some(sclera), Some(iris)) = (
        lightness.median_samples(sclera),
        lightness.median_samples(iris),
    ) else {
        return [0.0; 101];
    };
    let median = |p: [[f32; 3]; 2]| {
        let [lo, hi] = p.map(|p| lightness.measure(p));
        f64::midpoint(lo, hi)
    };
    let before = median(sclera) - median(iris);
    let min_contrast = before - (1.0 - f64::from(IRIS_CONTRAST_KEEP)) * before.max(0.0);
    let chroma_floor = SCLERA_C_FLOOR_ABS.max(SCLERA_C_FLOOR_REL * sclera_chroma);
    std::array::from_fn(|slider| {
        if slider == 0 {
            return 1.0;
        }
        let s = slider as f32 / 100.0;
        let sclera_l = median(sclera.map(|[l, a, b]| {
            if catchlight(l) {
                return [l, a, b];
            }
            let l2 = l.max(
                soft_clip(l * (0.2 * s).exp2(), 0.900, SCLERA_L_MAX_OK)
                    .min(l + SCLERA_DL_MAX_OK * s),
            );
            let c = a.hypot(b);
            let k = if c > chroma_floor {
                (chroma_floor + (c - chroma_floor) * (1.0 - 0.5 * s)) / c
            } else {
                1.0
            };
            [l2, a * k, b * k]
        }));
        let fits = |lambda: f32| {
            let iris_l = median(iris.map(|[l, a, b]| {
                if catchlight(l) {
                    return [l, a, b];
                }
                let l2 = l.max(
                    soft_clip(l * (0.12 * s * lambda).exp2(), 0.85, SCLERA_L_MAX_OK)
                        .min(l + IRIS_DL_MAX_OK * s),
                );
                [l2, a, b]
            }));
            sclera_l - iris_l >= min_contrast
        };
        if fits(1.0) {
            return 1.0;
        }
        // Candidate only: rank changes, masks, pupil, opacity and gamut are
        // accounted for by the complete layer's MT-1 check in contract §5.
        let (mut low, mut high) = (0.0, 1.0);
        for _ in 0..10 {
            let mid = f32::midpoint(low, high);
            if fits(mid) {
                low = mid;
            } else {
                high = mid;
            }
        }
        low
    })
}

pub(super) struct Histogram {
    min: f64,
    step: f64,
    count: usize,
    bins: Vec<usize>,
}

impl Histogram {
    pub(super) fn new(samples: impl Iterator<Item = f64> + Clone) -> Option<Self> {
        let (min, max, count) = samples
            .clone()
            .fold((f64::INFINITY, f64::NEG_INFINITY, 0), |(lo, hi, n), x| {
                (lo.min(x), hi.max(x), n + 1)
            });
        if count == 0 {
            return None;
        }
        let step = (max - min) / (BINS - 1) as f64;
        let bins = if step == 0.0 {
            vec![count]
        } else {
            let mut bins = vec![0; BINS];
            let inv = step.recip();
            for x in samples {
                let i = (((x - min) * inv + 0.5) as usize).min(BINS - 1);
                bins[i] += 1;
            }
            bins
        };
        Some(Self {
            min,
            step,
            count,
            bins,
        })
    }

    fn center(&self, bin: usize) -> f64 {
        self.min + self.step * bin as f64
    }

    fn rank(&self, rank: usize) -> usize {
        let mut seen = 0;
        self.bins
            .iter()
            .position(|&n| {
                seen += n;
                seen > rank
            })
            .unwrap_or(self.bins.len() - 1)
    }

    fn median_bins(&self) -> [usize; 2] {
        [self.rank((self.count - 1) / 2), self.rank(self.count / 2)]
    }

    fn median(&self) -> f64 {
        let [lo, hi] = self.median_bins().map(|i| self.center(i));
        f64::midpoint(lo, hi)
    }

    pub(super) fn percentile(&self, percent: usize) -> f64 {
        let rank = (self.count * percent).div_ceil(100) - 1;
        self.center(self.rank(rank))
    }
}
