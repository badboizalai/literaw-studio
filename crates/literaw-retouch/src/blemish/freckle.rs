//! Density and color consistency for small dark candidates (blemish-rules §4).

use super::kinds::Measurement;

/// Flag every member of a qualifying neighborhood. Each neighborhood is evaluated
/// against the original measurements so overlapping fields cannot grow by relabeling.
pub(super) fn fields(measured: &[Measurement], face_width: f32) -> Vec<bool> {
    let small_dark: Vec<_> = measured
        .iter()
        .enumerate()
        .filter(|(_, point)| point.candidate.r <= 0.008 && point.delta[0] < 0.0)
        .collect();
    let radius_sq = (0.05 * f64::from(face_width)).powi(2);
    let mut result = vec![false; measured.len()];
    let mut neighbors = Vec::new();
    for &(_, center) in &small_dark {
        neighbors.clear();
        let mut sum = [0.0; 2];
        let mut sum_sq = [0.0; 2];
        let mut count = 0_u32;
        for &(index, point) in &small_dark {
            let distance_sq = (point.center[0] - center.center[0]).powi(2)
                + (point.center[1] - center.center[1]).powi(2);
            if distance_sq <= radius_sq {
                neighbors.push(index);
                count += 1;
                for i in 0..2 {
                    sum[i] += point.delta[i];
                    sum_sq[i] += point.delta[i].powi(2);
                }
            }
        }
        let variance = |i: usize| {
            let n = f64::from(count);
            sum_sq[i] / n - (sum[i] / n).powi(2)
        };
        if count > 8 && variance(0) < 2.0_f64.powi(2) && variance(1) < 1.5_f64.powi(2) {
            for &index in &neighbors {
                result[index] = true;
            }
        }
    }
    result
}
