//! Latency statistics (TC-UNIT-SPKAI-001 part: p50/p95).
use serde::Serialize;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Dist {
    pub n: usize,
    pub p50: f64,
    pub p95: f64,
    pub p99: f64,
    pub max: f64,
}

/// Nearest-rank percentile (`p` in 0..=100) of an unsorted sample. Empty sample gives 0.
pub fn percentile(samples: &[f64], p: f64) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }
    let mut v = samples.to_vec();
    v.sort_by(f64::total_cmp);
    let rank = ((p / 100.0) * v.len() as f64).ceil().max(1.0) as usize;
    v[rank.min(v.len()) - 1]
}

pub fn dist(samples: &[f64]) -> Dist {
    Dist {
        n: samples.len(),
        p50: percentile(samples, 50.0),
        p95: percentile(samples, 95.0),
        p99: percentile(samples, 99.0),
        max: samples.iter().copied().fold(0.0, f64::max),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // TC-UNIT-SPKAI-001
    #[test]
    fn nearest_rank_percentiles() {
        let s: Vec<f64> = (1..=100).map(f64::from).collect();
        assert!((percentile(&s, 50.0) - 50.0).abs() < f64::EPSILON);
        assert!((percentile(&s, 95.0) - 95.0).abs() < f64::EPSILON);
        assert!((percentile(&s, 100.0) - 100.0).abs() < f64::EPSILON);
        assert!(percentile(&[], 50.0).abs() < f64::EPSILON);
        assert!((percentile(&[7.0], 95.0) - 7.0).abs() < f64::EPSILON);
    }
}
