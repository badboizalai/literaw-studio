//! Robust statistics on the downsampled face ROI.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]

const BINS: usize = 4096;

/// 1.4826 × median absolute deviation on finite samples with support ≥ 0.5.
/// Returns zero when the support is empty.
///
/// # Panics
/// Panics if the two planes differ in length.
#[must_use]
pub fn robust_sigma(x: &[f32], support: &[f32]) -> f32 {
    assert_eq!(x.len(), support.len());
    let samples = x.iter().zip(support).filter_map(|(&value, &weight)| {
        (weight >= 0.5 && value.is_finite()).then_some(f64::from(value))
    });
    median(samples.clone()).map_or(0.0, |center| {
        (1.4826 * median(samples.map(|value| (value - center).abs())).unwrap_or(0.0)) as f32
    })
}

fn median(samples: impl Iterator<Item = f64> + Clone) -> Option<f64> {
    let (min, max, count) = samples
        .clone()
        .fold((f64::INFINITY, f64::NEG_INFINITY, 0), |(lo, hi, n), x| {
            (lo.min(x), hi.max(x), n + 1)
        });
    if count == 0 {
        return None;
    }
    if min >= max {
        return Some(min);
    }

    let step = (max - min) / (BINS - 1) as f64;
    let inv_step = 1.0 / step;
    let mut histogram = vec![0_usize; BINS];
    for sample in samples {
        let bin = (((sample - min) * inv_step + 0.5) as usize).min(BINS - 1);
        histogram[bin] += 1;
    }
    let mut seen = 0;
    let mut low = None;
    for (i, hits) in histogram.into_iter().enumerate() {
        seen += hits;
        if seen > (count - 1) / 2 {
            let value = min + step * i as f64;
            let first = *low.get_or_insert(value);
            if seen > count / 2 {
                return Some(f64::midpoint(first, value));
            }
        }
    }
    None
}
