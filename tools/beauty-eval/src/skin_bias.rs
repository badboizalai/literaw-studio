//! Offline evaluation of R01 defaults from QA measurements and blinded panel scores.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::MonkGroup;

const BOOTSTRAPS: usize = 2_000;
const MIN_FACES: usize = 30;
const TRS_MIN: [f64; 4] = [1.0, 0.75, 0.55, 0.40];

/// One face per run at the default for the selected level. QA supplies the release
/// and final Monk label after independent annotation. No image data is required.
#[derive(Debug, Clone, Deserialize)]
pub struct FaceMeasurement {
    pub face_id: String,
    pub monk_score: u8,
    pub released: bool,
    pub trs_reliable: bool,
    pub trs: f64,
    /// Fraction, where 0.05 represents five percentage points.
    pub uneven_reduction: f64,
    pub mean_dl: f64,
    /// Signed, shortest Lab D50 hue change in degrees.
    pub delta_h_deg: f64,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Estimate {
    pub mean: f64,
    pub ci95: [f64; 2],
}

#[derive(Debug, PartialEq, Serialize)]
pub struct BiasMetrics {
    pub trs: Estimate,
    pub uneven_reduction: Estimate,
    pub mean_dl: Estimate,
    pub delta_h_deg: Estimate,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct BiasGroup {
    pub monk: MonkGroup,
    pub valid_faces: usize,
    pub excluded_faces: usize,
    pub metrics: Option<BiasMetrics>,
}

#[derive(Debug, PartialEq, Serialize)]
#[allow(clippy::struct_excessive_bools)] // Independent checks are included in the QA report.
pub struct BiasReport {
    pub level: u8,
    pub groups: Vec<BiasGroup>,
    pub trs_spread: Option<f64>,
    pub uneven_spread: Option<f64>,
    pub overall_trs: Option<f64>,
    pub trs_floor_met: bool,
    pub colour_limits_met: bool,
    pub design_target_met: bool,
    pub passed: bool,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum EvaluationError {
    #[error("retouch level must be in 0–3")]
    InvalidLevel,
    #[error("invalid or inconsistent Monk label")]
    InvalidMonk,
    #[error("face identifier is empty or duplicated")]
    InvalidFaceId,
    #[error("invalid or duplicate viewer–portrait rating")]
    InvalidRating,
}

fn monk_group(score: u8) -> Result<MonkGroup, EvaluationError> {
    MonkGroup::from_score(score).ok_or(EvaluationError::InvalidMonk)
}

// Fixed-seed SplitMix64, for reproducible statistical resampling.
fn next_random(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut value = *state;
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^ (value >> 31)
}

#[allow(clippy::cast_precision_loss)] // Counts fit in the exactly representable integer range.
fn count_as_f64(count: usize) -> f64 {
    count as f64
}

fn mean<const N: usize>(rows: impl Iterator<Item = [f64; N]>, count: usize) -> [f64; N] {
    let sums = rows.fold([0.0; N], |mut sums, row| {
        for (sum, value) in sums.iter_mut().zip(row) {
            *sum += value;
        }
        sums
    });
    sums.map(|sum| sum / count_as_f64(count))
}

fn bootstrap(rows: &[[f64; 4]]) -> BiasMetrics {
    let means = mean(rows.iter().copied(), rows.len());
    let mut state = 2027;
    let mut samples: [Vec<f64>; 4] = std::array::from_fn(|_| Vec::with_capacity(BOOTSTRAPS));
    for _ in 0..BOOTSTRAPS {
        let draws = (0..rows.len()).map(|_| {
            #[allow(clippy::cast_possible_truncation)] // Remainder is below rows.len().
            let index = (next_random(&mut state) % rows.len() as u64) as usize;
            rows[index]
        });
        for (column, draw_mean) in samples.iter_mut().zip(mean(draws, rows.len())) {
            column.push(draw_mean);
        }
    }
    let [trs, uneven_reduction, mean_dl, delta_h_deg] = std::array::from_fn(|i| {
        let column = &mut samples[i];
        column.sort_unstable_by(f64::total_cmp);
        Estimate {
            mean: means[i],
            ci95: [column[49], column[1949]], // Nearest-rank 2.5th and 97.5th percentiles.
        }
    });
    BiasMetrics {
        trs,
        uneven_reduction,
        mean_dl,
        delta_h_deg,
    }
}

fn spread(values: impl Iterator<Item = f64>) -> f64 {
    let (low, high) = values.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), value| {
        (low.min(value), high.max(value))
    });
    high - low
}

impl FaceMeasurement {
    fn valid_values(&self) -> Option<[f64; 4]> {
        let values = [
            self.trs,
            self.uneven_reduction,
            self.mean_dl,
            self.delta_h_deg,
        ];
        // The source fields are f32. Bound the finite f64 inputs to that
        // range before summing, so malformed inputs cannot overflow a mean.
        (self.released
            && self.trs_reliable
            && self.trs >= 0.0
            && self.uneven_reduction <= 1.0
            && self.delta_h_deg.abs() <= 180.0
            && values.iter().all(|v| v.abs() <= f64::from(f32::MAX)))
        .then_some(values)
    }
}

/// Evaluates one level against SPEC-R01 AC-R01-16 and REQ-R01-09/21/22.
/// Point estimates decide the gate. Percentile intervals describe uncertainty
/// within each Monk group using 2,000 face resamples with replacement.
///
/// # Errors
/// Returns an error for an invalid level, Monk label, or blank/duplicate face ID.
pub fn evaluate_bias(level: u8, faces: &[FaceMeasurement]) -> Result<BiasReport, EvaluationError> {
    let &floor = TRS_MIN
        .get(usize::from(level))
        .ok_or(EvaluationError::InvalidLevel)?;
    let mut by_group = BTreeMap::<_, Vec<_>>::new();
    let mut ids = HashSet::new();
    for face in faces {
        if face.face_id.trim().is_empty() || !ids.insert(face.face_id.trim()) {
            return Err(EvaluationError::InvalidFaceId);
        }
        by_group
            .entry(monk_group(face.monk_score)?)
            .or_default()
            .push(face);
    }

    let mut groups = Vec::with_capacity(MonkGroup::ALL.len());
    let mut all = Vec::new();
    for monk in MonkGroup::ALL {
        let mut group = by_group.remove(&monk).unwrap_or_default();
        group.sort_unstable_by_key(|face| face.face_id.as_str());
        let valid: Vec<_> = group
            .iter()
            .filter_map(|face| face.valid_values())
            .collect();
        groups.push(BiasGroup {
            monk,
            valid_faces: valid.len(),
            excluded_faces: group.len() - valid.len(),
            metrics: (valid.len() >= MIN_FACES).then(|| bootstrap(&valid)),
        });
        all.extend(valid);
    }

    let overall_trs = (!all.is_empty()).then(|| mean(all.iter().copied(), all.len())[0]);
    let trs_floor_met = overall_trs.is_some_and(|trs| {
        if level == 0 {
            all.iter().all(|v| (v[0] - 1.0).abs() <= f64::EPSILON)
        } else {
            trs + 1e-12 >= floor + 0.10 && all.iter().all(|v| v[0] >= floor)
        }
    });
    let colour_limits_met =
        !all.is_empty() && all.iter().all(|v| v[2].abs() <= 0.005 && v[3].abs() <= 1.0);
    let metrics = || groups.iter().filter_map(|group| group.metrics.as_ref());
    let covered = metrics().count() == MonkGroup::ALL.len();
    let trs_spread = covered.then(|| spread(metrics().map(|m| m.trs.mean)));
    let uneven_spread = covered.then(|| spread(metrics().map(|m| m.uneven_reduction.mean)));
    // Account for floating-point rounding at inclusive thresholds.
    let within = |value: Option<f64>, limit| value.is_some_and(|gap| gap <= limit + 1e-12);

    Ok(BiasReport {
        level,
        groups,
        trs_spread,
        uneven_spread,
        overall_trs,
        trs_floor_met,
        colour_limits_met,
        design_target_met: within(trs_spread, 0.03) && within(uneven_spread, 0.03),
        passed: trs_floor_met
            && colour_limits_met
            && within(trs_spread, 0.05)
            && within(uneven_spread, 0.05),
    })
}

/// QA attests the prerequisites of Concept §4.3 for the submitted panel.
#[derive(Debug, Default, Deserialize)]
pub struct BapProtocol {
    /// Randomized viewing order, blind variants, and calibrated sRGB displays.
    pub blinded_randomized_calibrated: bool,
    /// Vietnamese viewers with the required photographer, client and age mix.
    pub eligible_panel: bool,
    /// Released RAW portraits with the required diversity, contextual variants,
    /// and the separate non-portrait set.
    pub eligible_image_set: bool,
}

/// Matched scores for one viewer and released portrait, after decoding the blind
/// variants. Both arrays are ordered [naturalness, skin appearance] (Likert 1–5).
#[derive(Debug, Clone, Deserialize)]
pub struct BapRating {
    pub viewer_id: String,
    pub portrait_id: String,
    pub monk_score: u8,
    pub default_scores: [u8; 2],
    pub reference_scores: [u8; 2],
    /// True only when the default wins against the ×1.5 variant.
    pub prefers_default: bool,
}

#[derive(Debug, Serialize)]
pub struct BapReport {
    pub viewers: usize,
    pub portraits: usize,
    pub pairs: usize,
    pub default_win_rate: Option<f64>,
    pub default_means: Option<[f64; 2]>,
    pub reference_means: Option<[f64; 2]>,
    /// In `MonkGroup::ALL` order. Absent groups prevent acceptance.
    pub group_default_means: [Option<[f64; 2]>; 4],
    pub passed: bool,
}

/// Scores a panel for one default against AC-R01-17. Use one evaluation per
/// level/context. Each matched response contributes once to its group and the panel.
///
/// # Errors
/// Returns an error for invalid scores, unknown/inconsistent Monk labels,
/// blank identifiers, or duplicate viewer–portrait pairs.
pub fn evaluate_bap(
    protocol: &BapProtocol,
    ratings: &[BapRating],
) -> Result<BapReport, EvaluationError> {
    let mut viewers = HashSet::new();
    let mut portraits = HashMap::new();
    let mut pairs = HashSet::new();
    let mut by_group = BTreeMap::<_, Vec<_>>::new();
    for row in ratings {
        let viewer = row.viewer_id.trim();
        let portrait = row.portrait_id.trim();
        let group = monk_group(row.monk_score)?;
        if viewer.is_empty()
            || portrait.is_empty()
            || !pairs.insert((viewer, portrait))
            || !row
                .default_scores
                .iter()
                .chain(&row.reference_scores)
                .all(|v| (1..=5).contains(v))
        {
            return Err(EvaluationError::InvalidRating);
        }
        if portraits
            .insert(portrait, row.monk_score)
            .is_some_and(|score| score != row.monk_score)
        {
            return Err(EvaluationError::InvalidMonk);
        }
        viewers.insert(viewer);
        by_group
            .entry(group)
            .or_default()
            .push(row.default_scores.map(f64::from));
    }
    let default_means = (!ratings.is_empty()).then(|| {
        mean(
            ratings.iter().map(|r| r.default_scores.map(f64::from)),
            ratings.len(),
        )
    });
    let reference_means = (!ratings.is_empty()).then(|| {
        mean(
            ratings.iter().map(|r| r.reference_scores.map(f64::from)),
            ratings.len(),
        )
    });
    let wins = ratings.iter().filter(|r| r.prefers_default).count();
    let default_win_rate =
        (!ratings.is_empty()).then(|| count_as_f64(wins) / count_as_f64(ratings.len()));
    let group_default_means = MonkGroup::ALL.map(|group| {
        by_group
            .get(&group)
            .map(|scores| mean(scores.iter().copied(), scores.len()))
    });
    let passed = protocol.blinded_randomized_calibrated
        && protocol.eligible_panel
        && protocol.eligible_image_set
        && viewers.len() >= 30
        && portraits.len() >= 60
        && default_win_rate.is_some_and(|rate| rate >= 0.70)
        && default_means
            .zip(reference_means)
            .is_some_and(|(default, reference)| {
                (0..2).all(|axis| {
                    default[axis] + 0.3 + 1e-12 >= reference[axis]
                        && group_default_means.iter().all(|group| {
                            group.is_some_and(|scores| scores[axis] + 0.5 + 1e-12 >= default[axis])
                        })
                })
            });
    Ok(BapReport {
        viewers: viewers.len(),
        portraits: portraits.len(),
        pairs: ratings.len(),
        default_win_rate,
        default_means,
        reference_means,
        group_default_means,
        passed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn faces() -> Vec<FaceMeasurement> {
        [1, 4, 6, 10]
            .into_iter()
            .flat_map(|monk_score| {
                (0..30).map(move |index| FaceMeasurement {
                    face_id: format!("{monk_score}-{index}"),
                    monk_score,
                    released: true,
                    trs_reliable: true,
                    trs: if index < 15 { 0.875 } else { 1.0 },
                    uneven_reduction: 0.2,
                    mean_dl: 0.002,
                    delta_h_deg: -0.5,
                })
            })
            .collect()
    }

    // TC-GOLD-SKIN-004
    #[test]
    fn computes_reproducible_intervals_and_separates_targets_from_gates() {
        let mut rows = faces();
        for face in &mut rows[90..] {
            face.uneven_reduction += 0.04;
        }
        let report = evaluate_bias(1, &rows).unwrap();
        assert!(report.passed);
        assert!(!report.design_target_met);
        let estimate = &report.groups[0].metrics.as_ref().unwrap().trs;
        assert!((estimate.mean - 0.9375).abs() < 1e-12);
        assert!(estimate.ci95[0] < estimate.mean && estimate.ci95[1] > estimate.mean);
        assert_eq!(report, evaluate_bias(1, &rows).unwrap());
        rows.reverse();
        assert_eq!(report, evaluate_bias(1, &rows).unwrap());
        for face in &mut rows[..30] {
            face.uneven_reduction += 0.02;
        }
        assert!(!evaluate_bias(1, &rows).unwrap().passed);
    }

    // TC-GOLD-SKIN-004
    #[test]
    fn missing_or_invalid_faces_cannot_fill_coverage() {
        let mut rows = faces();
        rows[90].released = false;
        rows[91].trs_reliable = false;
        rows[92].delta_h_deg = f64::NAN;
        let report = evaluate_bias(1, &rows).unwrap();
        assert!(!report.passed);
        assert_eq!(report.groups[3].valid_faces, 27);
        assert_eq!(report.groups[3].excluded_faces, 3);
        assert!(report.groups[3].metrics.is_none());
        assert!(!evaluate_bias(1, &[]).unwrap().passed);
        rows.push(rows[0].clone());
        assert!(evaluate_bias(1, &rows).is_err());
    }

    // TC-GOLD-SKIN-004
    #[test]
    fn individual_trs_and_colour_cannot_be_hidden_by_group_means() {
        let mut rows = faces();
        rows[0].trs = 0.74;
        assert!(!evaluate_bias(1, &rows).unwrap().passed);
        rows[0].trs = 0.875;
        rows[0].mean_dl = -0.006;
        assert!(!evaluate_bias(1, &rows).unwrap().passed);
        rows[0].mean_dl = 0.002;
        rows[0].delta_h_deg = -1.1;
        assert!(!evaluate_bias(1, &rows).unwrap().passed);
    }

    // TC-E2E-SKIN-001 — synthetic scores test the evaluator, not the human acceptance panel.
    #[test]
    fn bap_requires_protocol_coverage_and_both_axes() {
        let mut protocol = BapProtocol {
            blinded_randomized_calibrated: true,
            eligible_panel: true,
            eligible_image_set: true,
        };
        let mut votes: Vec<_> = (0..60)
            .map(|portrait| BapRating {
                viewer_id: (portrait % 30).to_string(),
                portrait_id: portrait.to_string(),
                monk_score: [2, 4, 6, 9][portrait / 15],
                default_scores: [4, 4],
                reference_scores: [4, 4],
                prefers_default: true,
            })
            .collect();
        assert!(evaluate_bap(&protocol, &votes).unwrap().passed);
        assert!(!evaluate_bap(&protocol, &votes[..59]).unwrap().passed);
        protocol.blinded_randomized_calibrated = false;
        assert!(!evaluate_bap(&protocol, &votes).unwrap().passed);
        protocol.blinded_randomized_calibrated = true;
        for vote in &mut votes[..15] {
            vote.default_scores[1] = 3;
        }
        let report = evaluate_bap(&protocol, &votes).unwrap();
        assert!(!report.passed);
        assert_eq!(report.group_default_means[0], Some([4.0, 3.0]));
        for vote in &mut votes[..15] {
            vote.default_scores[1] = 4;
        }
        for vote in &mut votes[..19] {
            vote.prefers_default = false;
        }
        assert!(!evaluate_bap(&protocol, &votes).unwrap().passed);
        votes[18].prefers_default = true;
        assert!(evaluate_bap(&protocol, &votes).unwrap().passed);
        votes.push(votes[0].clone());
        assert!(evaluate_bap(&protocol, &votes).is_err());
    }
}
