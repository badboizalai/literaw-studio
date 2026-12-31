//! CPU reference for `teeth_whiten` (REQ-R04-07..09, -11; `feature-color-math.md` §3.5, §3.7, §5).
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]

use literaw_ai::parsing::smoothstep;
use literaw_color::{measure::Mt0, oklab::OklabWork};

use super::{
    CapHit, FeatureError, FeatureSkip, FeatureStats, TeethWhitenParams, caps,
    gamut::gamut_map_chroma_work, soft_clip,
};

/// Soft-clip knee for teeth brightening (`feature-color-math.md` §3.5).
const TEETH_KNEE_OK: f32 = 0.88;
/// Minimum `area(teeth) / area(mouth_inner)` (REQ-R04-07).
const MIN_AREA_RATIO: f32 = 0.05;
/// Hard caps in CIELAB D50 MT-1 (`feature-color-math.md` §5).
const L95_MAX_LAB: f64 = 92.0;
const DL_MAX_LAB: f64 = 10.0;
const B_FLOOR_ABS_LAB: f64 = 3.0;
const B_FLOOR_REL_LAB: f64 = 0.35;
const HUE_RANGE_DEG: [f64; 2] = [60.0, 105.0];
const HUE_MIN_C_LAB: f64 = 3.0;
const CAP_EPS: f64 = 1e-7;
const CAP_BISECT_STEPS: usize = 24;

/// Borrowed masks for one `teeth_whiten` mouth ROI. An empty plane means "not available".
#[derive(Debug, Clone, Copy)]
pub struct TeethInput<'a> {
    /// ROI width in pixels.
    pub width: u32,
    /// ROI height in pixels.
    pub height: u32,
    /// Teeth alpha mask (`[0, 1]`).
    pub teeth: &'a [f32],
    /// Mouth cavity alpha mask (`[0, 1]`).
    pub mouth_inner: &'a [f32],
    /// `teeth.low_confidence` from SPEC-M04.
    pub low_confidence: bool,
}

/// Output metadata from one `teeth_whiten` pass.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TeethApplyReport {
    /// Why the layer was not applied (REQ-R04-07); the pixels are then untouched.
    pub skipped: Option<FeatureSkip>,
    /// Per-[`CapHit`] pixel counts (non-zero entries only).
    pub cap_hits: Vec<(CapHit, u32)>,
}

/// Reusable CPU reference evaluator for `teeth_whiten`.
pub struct TeethWhitener {
    oklab: OklabWork,
    measure: Mt0,
}

impl TeethWhitener {
    /// Builds the P04 color transforms (`OklabWork`, `Mt0`).
    ///
    /// # Errors
    /// Returns [`FeatureError`] if the P04 color matrices cannot be constructed.
    pub fn new() -> Result<Self, FeatureError> {
        let oklab = OklabWork::new().map_err(|e| FeatureError::Gpu(e.to_string()))?;
        let measure = Mt0::new().map_err(|e| FeatureError::Gpu(e.to_string()))?;
        Ok(Self { oklab, measure })
    }

    /// Applies `teeth_whiten` in place on the Oklab mouth ROI (`[L, a, b]` per pixel).
    ///
    /// Area and hard caps are measured on the planes given here, so pass the whole mouth ROI,
    /// not a tile (§5). `opacity` is normalized in `0.0..=1.0`. Pixels with `w · |Δ| == 0` keep
    /// their exact input bits.
    ///
    /// # Errors
    /// Returns [`FeatureError`] on mismatched plane dimensions.
    // `float_cmp`: only a delta that changes nothing may keep the input bits.
    #[allow(clippy::too_many_lines, clippy::float_cmp)]
    pub fn apply(
        &self,
        stats: &FeatureStats,
        oklab_pixels: &mut [[f32; 3]],
        input: &TeethInput<'_>,
        params: TeethWhitenParams,
        opacity: f32,
    ) -> Result<TeethApplyReport, FeatureError> {
        let (width, height) = (input.width as usize, input.height as usize);
        let len = width
            .checked_mul(height)
            .ok_or_else(|| FeatureError::Gpu("teeth ROI dimensions overflow".into()))?;
        let plane_ok = |plane: &[f32]| plane.is_empty() || plane.len() == len;
        if oklab_pixels.len() != len || !plane_ok(input.teeth) || !plane_ok(input.mouth_inner) {
            return Err(FeatureError::Gpu(
                "teeth_whiten plane lengths do not match dimensions".into(),
            ));
        }
        let teeth_stats = match visible_teeth(stats, input) {
            Ok(teeth_stats) => teeth_stats,
            Err(reason) => {
                return Ok(TeethApplyReport {
                    skipped: Some(reason),
                    cap_hits: Vec::new(),
                });
            }
        };
        let opacity = opacity.clamp(0.0, 1.0);
        if params.amount == 0 || opacity == 0.0 {
            return Ok(TeethApplyReport::default());
        }

        let region: Vec<usize> = (0..len).filter(|&i| input.teeth[i] >= 0.5).collect();
        let sigma_a = if teeth_stats.sigma_a > 0.0 {
            teeth_stats.sigma_a
        } else {
            // Positive floor: one bin of the 4096-bin histogram (§2, §3.3).
            let (lo, hi) = region
                .iter()
                .map(|&i| oklab_pixels[i][1])
                .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), a| {
                    (lo.min(a), hi.max(a))
                });
            ((hi - lo) / 4095.0).max(1e-5)
        };
        let gate = [2.0, 4.0].map(|k| teeth_stats.a_med + k * sigma_a);
        let radius = (0.01 * stats.iod_px.max(0.0)).round() as usize;
        let eroded = erode(input.teeth, width, height, radius);

        // 1. Weighted candidate deltas (§3.5).
        let s = f32::from(params.amount) / 100.0;
        let gain = 2.0_f32.powf(0.17 * s);
        let b_floor = caps::TEETH_B_FLOOR_ABS.max(caps::TEETH_B_FLOOR_REL * teeth_stats.b_med);
        let whiten_b = teeth_stats.b_med > caps::TEETH_B_FLOOR_ABS;
        let (mut l_max_hits, mut b_floor_hits) = (0_u32, 0_u32);
        let mut deltas: Vec<(usize, [f32; 3])> = Vec::new();
        for (i, &[l, a, b]) in oklab_pixels.iter().enumerate() {
            let w = eroded[i].clamp(0.0, 1.0) * (1.0 - smoothstep(gate[0], gate[1], a)) * opacity;
            if w <= 0.0 {
                continue;
            }
            let l1 = l * gain;
            let l2 = l.max(
                soft_clip(l1, TEETH_KNEE_OK, caps::TEETH_L_MAX_OK)
                    .min(l + caps::TEETH_DL_MAX_OK * s),
            );
            let a2 = if a > 0.0 { a * (1.0 - 0.3 * s) } else { a };
            let above_floor = whiten_b && b > b_floor;
            let b2 = if above_floor {
                b_floor + (b - b_floor) * (1.0 - 0.6 * s)
            } else {
                b
            };
            if input.teeth[i] >= 0.5 {
                l_max_hits += u32::from(l1 > TEETH_KNEE_OK);
                b_floor_hits += u32::from(!above_floor);
            }
            deltas.push((i, [w * (l2 - l), w * (a2 - a), w * (b2 - b)]));
        }

        // 2. Blend with scaled deltas and map into gamut (§3.7); unchanged pixels keep their bits.
        let orig = oklab_pixels.to_vec();
        let render = |k_l: f32, k_ab: f32| {
            let mut out = orig.clone();
            let mut gamut_hits = 0_u32;
            for &(i, [dl, da, db]) in &deltas {
                let [l, a, b] = orig[i];
                let px = [l + dl * k_l, a + da * k_ab, b + db * k_ab];
                if px != orig[i] {
                    let (mapped, hit) = gamut_map_chroma_work(&self.oklab, px);
                    out[i] = mapped;
                    gamut_hits += u32::from(hit);
                }
            }
            (out, gamut_hits)
        };

        // 3. Verify §5 in Lab D50 and pull only the offending part back toward the input.
        let before = self.measure_region(&orig, &region);
        let check = |k_l: f32, k_ab: f32| {
            self.measure_region(&render(k_l, k_ab).0, &region)
                .caps(&before)
        };
        let (mut k_l, mut k_ab) = (1.0_f32, 1.0_f32);
        let first = check(k_l, k_ab);
        if !(first.b && first.hue) {
            if !first.b {
                b_floor_hits = region.len() as u32;
            }
            k_ab = largest_passing(|k| {
                let c = check(k_l, k);
                c.b && c.hue
            });
        }
        if !check(k_l, k_ab).lightness {
            l_max_hits = region.len() as u32;
            k_l = largest_passing(|k| check(k, k_ab).lightness);
        }
        // Lightness and chroma interact through the MT-1 tone curve: scale both if needed.
        if !check(k_l, k_ab).all() {
            let k = largest_passing(|k| check(k_l * k, k_ab * k).all());
            k_l *= k;
            k_ab *= k;
        }
        let (out, gamut_hits) = render(k_l, k_ab);
        oklab_pixels.copy_from_slice(&out);

        let cap_hits = [
            (CapHit::TeethLMax, l_max_hits),
            (CapHit::TeethBFloor, b_floor_hits),
            (CapHit::Gamut, gamut_hits),
        ];
        Ok(TeethApplyReport {
            skipped: None,
            cap_hits: cap_hits.into_iter().filter(|hit| hit.1 > 0).collect(),
        })
    }

    /// MT-1 Lab D50 aggregates over a non-empty region.
    fn measure_region(&self, pixels: &[[f32; 3]], region: &[usize]) -> RegionLab {
        let mut ls = Vec::with_capacity(region.len());
        let mut sum = [0.0_f64; 3];
        for &i in region {
            let rgb = self.oklab.to_work(pixels[i].map(f64::from));
            let lab = self.measure.mt1(rgb.map(|c| c as f32));
            ls.push(lab[0]);
            for (acc, v) in sum.iter_mut().zip(lab) {
                *acc += v;
            }
        }
        ls.sort_by(f64::total_cmp);
        let n = region.len() as f64;
        let [l_mean, a_mean, b_mean] = sum.map(|v| v / n);
        let hue = b_mean.atan2(a_mean).to_degrees();
        RegionLab {
            l_mean,
            l95: ls[((0.95 * n).ceil() as usize).clamp(1, ls.len()) - 1],
            b_mean,
            hue_excess: if a_mean.hypot(b_mean) < HUE_MIN_C_LAB {
                0.0
            } else {
                (HUE_RANGE_DEG[0] - hue)
                    .max(hue - HUE_RANGE_DEG[1])
                    .max(0.0)
            },
        }
    }
}

struct RegionLab {
    l_mean: f64,
    l95: f64,
    b_mean: f64,
    /// Degrees outside [`HUE_RANGE_DEG`]; 0 when the mean chroma is below [`HUE_MIN_C_LAB`].
    hue_excess: f64,
}

impl RegionLab {
    /// §5 teeth rows; an input that already violates a cap must not get worse.
    fn caps(&self, before: &Self) -> CapChecks {
        CapChecks {
            lightness: self.l95 <= before.l95.max(L95_MAX_LAB) + CAP_EPS
                && self.l_mean - before.l_mean <= DL_MAX_LAB + CAP_EPS,
            b: before.b_mean <= B_FLOOR_ABS_LAB
                || self.b_mean >= B_FLOOR_ABS_LAB.max(B_FLOOR_REL_LAB * before.b_mean) - CAP_EPS,
            hue: self.hue_excess <= before.hue_excess + CAP_EPS,
        }
    }
}

struct CapChecks {
    lightness: bool,
    b: bool,
    hue: bool,
}

impl CapChecks {
    const fn all(&self) -> bool {
        self.lightness && self.b && self.hue
    }
}

/// Teeth statistics, or the reason the layer must be skipped (REQ-R04-07).
fn visible_teeth(
    stats: &FeatureStats,
    input: &TeethInput<'_>,
) -> Result<super::RegionStats, FeatureSkip> {
    if input.teeth.is_empty() || input.mouth_inner.is_empty() {
        return Err(FeatureSkip::AiLowConfidence);
    }
    let area = |plane: &[f32]| plane.iter().filter(|&&alpha| alpha >= 0.5).count() as f32;
    let (teeth, mouth) = (area(input.teeth), area(input.mouth_inner));
    if teeth == 0.0 || mouth == 0.0 || teeth < MIN_AREA_RATIO * mouth {
        return Err(FeatureSkip::TeethNotVisible);
    }
    if input.low_confidence {
        return Err(FeatureSkip::AiLowConfidence);
    }
    stats.teeth.ok_or(FeatureSkip::TeethNotVisible)
}

/// Largest bisected `k ∈ [0, 1)` that passes; 0 if none does.
fn largest_passing(ok: impl Fn(f32) -> bool) -> f32 {
    let (mut lo, mut hi) = (0.0_f32, 1.0_f32);
    for _ in 0..CAP_BISECT_STEPS {
        let mid = 0.5 * (lo + hi);
        if ok(mid) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    lo
}

/// Separable square erosion, clamped at the ROI edge.
fn erode(mask: &[f32], width: usize, height: usize, radius: usize) -> Vec<f32> {
    if radius == 0 {
        return mask.to_vec();
    }
    let window = |c: usize, n: usize| c.saturating_sub(radius)..(c + radius + 1).min(n);
    let mut rows = vec![0.0_f32; mask.len()];
    for (i, out) in rows.iter_mut().enumerate() {
        let (x, y) = (i % width, i / width);
        *out = window(x, width).fold(1.0, |m, nx| m.min(mask[y * width + nx]));
    }
    let mut eroded = vec![0.0_f32; mask.len()];
    for (i, out) in eroded.iter_mut().enumerate() {
        let (x, y) = (i % width, i / width);
        *out = window(y, height).fold(1.0, |m, ny| m.min(rows[ny * width + x]));
    }
    eroded
}
