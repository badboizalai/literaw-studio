//! Độ trôi nhận diện Procrustes và bất đối xứng (`warp-math.md` §5; Gower 1975).
use super::{FaceFrame, V2};

/// Landmark nằm trên trục giữa của `canonical_face_model`, không có cặp đối xứng.
const MIDLINE: [u16; 28] = [
    0, 1, 2, 4, 5, 6, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 94, 151, 152, 164, 168, 175,
    195, 197, 199, 200,
];

/// RMS của `P − (s·R·Q + t)` với phép similarity tối ưu, không lật gương.
///
/// Trong 2D nghiệm SVD rút về một hệ số phức `s·R = Σ conj(q̂)·p̂ / Σ|q̂|²`.
#[must_use]
#[allow(clippy::cast_precision_loss, clippy::many_single_char_names)] // vài trăm điểm; ký hiệu contract
pub fn procrustes_rms(p: &[V2], q: &[V2]) -> f64 {
    let n = p.len().min(q.len());
    if n == 0 {
        return 0.0;
    }
    let k = 1.0 / n as f64;
    let centre = |s: &[V2]| s[..n].iter().fold(V2::default(), |m, &v| m + v) * k;
    let (pc, qc) = (centre(p), centre(q));
    let pairs = || p.iter().zip(q).map(|(&p, &q)| (p - pc, q - qc));
    let (mut re, mut im, mut qq) = (0.0, 0.0, 0.0);
    for (p, q) in pairs() {
        re += q.dot(p);
        im += q.x * p.y - q.y * p.x;
        qq += q.dot(q);
    }
    if qq > 0.0 {
        (re, im) = (re / qq, im / qq);
    }
    let sum: f64 = pairs()
        .map(|(p, q)| {
            let e = p - V2::new(re * q.x - im * q.y, re * q.y + im * q.x);
            e.dot(e)
        })
        .sum();
    (sum * k).sqrt()
}

/// `id_drift`: RMS Procrustes chia IOD.
#[must_use]
pub fn id_drift(frame: &FaceFrame, px: &[V2], warped: &[V2]) -> f64 {
    procrustes_rms(px, warped) / frame.iod
}

/// `asym_pct` trên 478 landmark trước/sau warp.
///
/// Hai trung bình chỉ cần biết điểm thuộc bên nào, nên bảng cặp rút về trục giữa và hai dải chỉ số.
#[must_use]
pub fn asym_pct(frame: &FaceFrame, px: &[V2], warped: &[V2]) -> f64 {
    let mut side = [(0.0, 0.0); 2];
    for ((&p, &q), i) in px.iter().zip(warped).zip(0u16..) {
        if !MIDLINE.contains(&i) {
            let left = matches!(i, 248..=467 | 473..=477);
            let (sum, count) = &mut side[usize::from(left)];
            *sum += (q - p).norm();
            *count += 1.0;
        }
    }
    let [right, left] = side.map(|(sum, count)| if count > 0.0 { sum / count } else { 0.0 });
    100.0 * (left - right).abs() / frame.w
}
