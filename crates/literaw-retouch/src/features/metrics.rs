//! Measurements of the canonical R04 observation crop (feature-color-math.md §6).

use literaw_color::{ColorError, measure::Mt0, oklab::OklabWork};

use super::{CapHit, FeatureMetrics};

/// Number of affected and eligible pixels for one hard cap.
pub struct CapActivity {
    /// Hard cap reported by the renderer.
    pub cap: CapHit,
    /// Pixels where the cap activated.
    pub hits: u32,
    /// Eligible pixels in the relevant region.
    pub pixels: u32,
}

/// Aligned before/after Oklab pixels and masks for one face at width 384.
#[allow(missing_docs)]
pub struct FeatureCrop {
    pub before: Vec<[f32; 3]>,
    pub after: Vec<[f32; 3]>,
    pub sclera: Vec<f32>,
    pub iris: Vec<f32>,
    pub teeth: Vec<f32>,
    pub lips: Vec<f32>,
    pub vessel_weight: Vec<f32>,
    pub cap_activity: Vec<CapActivity>,
}

/// Reuses the P04 transforms across all faces in a measurement pass.
pub struct FeatureMeter {
    oklab: OklabWork,
    measure: Mt0,
}

// The input is bounded by the crop size and the final DTO uses f32.
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
impl FeatureMeter {
    /// # Errors
    /// A color transform could not be constructed.
    pub fn new() -> Result<Self, ColorError> {
        Ok(Self {
            oklab: OklabWork::new()?,
            measure: Mt0::new()?,
        })
    }

    /// Measures the available regions. Missing planes or ratios with no denominator yield null.
    #[must_use]
    pub fn measure(&self, face_id: String, crop: &FeatureCrop) -> Option<FeatureMetrics> {
        if crop.before.is_empty() || crop.before.len() != crop.after.len() {
            return None;
        }
        let [sclera, iris, teeth, lips] =
            [&crop.sclera, &crop.iris, &crop.teeth, &crop.lips].map(|mask| self.region(crop, mask));
        let cap_hits = crop
            .cap_activity
            .iter()
            .filter(|cap| cap.pixels > 0 && u64::from(cap.hits) * 20 > u64::from(cap.pixels))
            .map(|cap| cap.cap)
            .fold(Vec::new(), |mut caps, cap| {
                if !caps.contains(&cap) {
                    caps.push(cap);
                }
                caps
            });
        let means = |region: &Region, channel| region.mean.map(|m| m[channel] as f32);
        let delta = |region: &Region| (region.mean[1][0] - region.mean[0][0]) as f32;
        let chroma_ratio = |region: &Region| ratio(region.mean[1][3], region.mean[0][3]);
        Some(FeatureMetrics {
            face_id,
            sclera_l_star: sclera.as_ref().map(|r| means(r, 0)),
            sclera_dl_star: sclera.as_ref().map(delta),
            sclera_c_ratio: sclera.as_ref().and_then(chroma_ratio),
            redness_reduction: redness_reduction(crop),
            iris_dl_star: iris.as_ref().map(delta),
            iris_contrast_ratio: sclera
                .as_ref()
                .zip(iris.as_ref())
                .and_then(|(s, i)| ratio(s.median[1] - i.median[1], s.median[0] - i.median[0])),
            teeth_l_star: teeth.as_ref().map(|r| means(r, 0)),
            teeth_l95: teeth.as_ref().map(|r| r.after_l95 as f32),
            teeth_b_star: teeth.as_ref().map(|r| means(r, 2)),
            yellow_reduction: teeth
                .as_ref()
                .and_then(|r| ratio(r.mean[1][2], r.mean[0][2]))
                .map(|r| 1.0 - r),
            teeth_vs_sclera_dl: teeth
                .as_ref()
                .zip(sclera.as_ref())
                .map(|(t, s)| (t.mean[1][0] - s.mean[1][0]) as f32),
            lip_dh: lips.as_ref().and_then(|r| {
                let [[_, a0, b0, _], [_, a1, b1, _]] = r.mean;
                if a0.hypot(b0) == 0.0 || a1.hypot(b1) == 0.0 {
                    return None;
                }
                let dh = (b1.atan2(a1) - b0.atan2(a0)).to_degrees();
                Some(((dh + 180.0).rem_euclid(360.0) - 180.0) as f32)
            }),
            lip_c_ratio: lips.as_ref().and_then(chroma_ratio),
            cap_hits,
        })
    }

    fn region(&self, crop: &FeatureCrop, mask: &[f32]) -> Option<Region> {
        if mask.len() != crop.before.len() {
            return None;
        }
        let mut sums = [[0.0; 4]; 2];
        let mut lightness = [Vec::new(), Vec::new()];
        for ((&before, &after), &alpha) in crop.before.iter().zip(&crop.after).zip(mask) {
            if alpha < 0.5 || !alpha.is_finite() {
                continue;
            }
            let labs = [before, after].map(|p| {
                self.measure
                    .mt1(self.oklab.to_work(p.map(f64::from)).map(|v| v as f32))
            });
            if !labs.iter().flatten().all(|v| v.is_finite()) {
                continue;
            }
            for ((sum, values), [l, a, b]) in sums.iter_mut().zip(&mut lightness).zip(labs) {
                for (sum, value) in sum.iter_mut().zip([l, a, b, a.hypot(b)]) {
                    *sum += value;
                }
                values.push(l);
            }
        }
        let count = lightness[0].len();
        if count == 0 {
            return None;
        }
        for values in &mut lightness {
            values.sort_unstable_by(f64::total_cmp);
        }
        Some(Region {
            mean: sums.map(|sum| sum.map(|x| x / count as f64)),
            median: lightness.each_ref().map(|l| median(l)),
            after_l95: lightness[1][(count * 95).div_ceil(100) - 1],
        })
    }
}

struct Region {
    // [L*, a*, b*, C*ab] before and after.
    mean: [[f64; 4]; 2],
    median: [f64; 2],
    after_l95: f64,
}

fn median(sorted: &[f64]) -> f64 {
    f64::midpoint(sorted[(sorted.len() - 1) / 2], sorted[sorted.len() / 2])
}

#[allow(clippy::cast_possible_truncation)] // the wire DTO uses f32
fn ratio(after: f64, before: f64) -> Option<f32> {
    let value = (after / before) as f32;
    (before > 0.0 && value.is_finite()).then_some(value)
}

fn redness_reduction(crop: &FeatureCrop) -> Option<f32> {
    if crop.vessel_weight.len() != crop.before.len() || crop.sclera.len() != crop.before.len() {
        return None;
    }
    let mut baseline: Vec<_> = crop
        .before
        .iter()
        .zip(&crop.sclera)
        .filter_map(|(p, &alpha)| (alpha >= 0.5 && p[1].is_finite()).then_some(f64::from(p[1])))
        .collect();
    if baseline.is_empty() {
        return None;
    }
    baseline.sort_unstable_by(f64::total_cmp);
    let centre = median(&baseline);
    let mut excess = [0.0; 2];
    for ((before, after), &weight) in crop.before.iter().zip(&crop.after).zip(&crop.vessel_weight) {
        if weight > 0.5 && before[1].is_finite() && after[1].is_finite() {
            excess[0] += (f64::from(before[1]) - centre).max(0.0);
            excess[1] += (f64::from(after[1]) - centre).max(0.0);
        }
    }
    ratio(excess[1], excess[0]).map(|r| 1.0 - r)
}
