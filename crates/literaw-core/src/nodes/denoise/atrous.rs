//! N04N — biến đổi đối lập, wavelet à trous B3 và co hệ số (SPEC-P09 plan §2.3, §2.5).
//!
//! Clean-room: Starck, Murtagh & Bijaoui 1998; Starck & Murtagh 2002.

use rayon::prelude::*;

use super::DenoiseConsts;
use crate::ops::pyramid::Plane;

const INV_SQRT2: f32 = std::f32::consts::FRAC_1_SQRT_2;
const INV_SQRT3: f32 = 0.577_350_26;
const INV_SQRT6: f32 = 0.408_248_3;

/// `d_c` thiếu, ≤ 0 hoặc không hữu hạn ⇒ 1 (REQ-P09-01).
fn gain(d: f32) -> f32 {
    if d.is_finite() && d > 0.0 { d } else { 1.0 }
}

/// Camera RGB → `[Y, C1, C2]`, `u_c = x_c·d_c`. NaN/±Inf ⇒ 0, giá trị âm giữ nguyên (REQ-P09-15).
#[must_use]
pub fn to_opp(x: [f32; 3], d: [f32; 3]) -> [f32; 3] {
    let u: [f32; 3] = std::array::from_fn(|c| {
        let v = x[c] * gain(d[c]);
        if v.is_finite() { v } else { 0.0 }
    });
    [
        (u[0] + u[1] + u[2]) * INV_SQRT3,
        (u[0] - u[2]) * INV_SQRT2,
        (u[0] - 2.0 * u[1] + u[2]) * INV_SQRT6,
    ]
}

/// Nghịch đảo của [`to_opp`] (ma trận chuyển vị rồi chia `d_c`).
#[must_use]
pub fn from_opp(o: [f32; 3], d: [f32; 3]) -> [f32; 3] {
    let [y, c1, c2] = o;
    let base = y * INV_SQRT3;
    let u = [
        base + c1 * INV_SQRT2 + c2 * INV_SQRT6,
        base - 2.0 * c2 * INV_SQRT6,
        base - c1 * INV_SQRT2 + c2 * INV_SQRT6,
    ];
    std::array::from_fn(|c| u[c] / gain(d[c]))
}

/// Co hệ số `w − (1 − r)·clamp(w, −T, T)`, `t ≥ 0` (REQ-P09-04).
#[inline]
#[must_use]
pub fn shrink(w: f32, t: f32, r: f32) -> f32 {
    w - (1.0 - r) * w.clamp(-t, t)
}

/// Phản xạ không lặp mép (`… 2 1 0 1 2 …`), đúng cả khi độ lệch lớn hơn ảnh.
fn mirror(i: usize, off: isize, n: usize) -> usize {
    if n <= 1 {
        return 0;
    }
    let period = 2 * (n - 1);
    let k = i
        .cast_signed()
        .wrapping_add(off)
        .rem_euclid(period.cast_signed())
        .cast_unsigned();
    k.min(period - k)
}

/// Một thang: B3 tách được, giãn `step`.
#[allow(clippy::needless_range_loop)] // stencil: nhiều hàng cùng chỉ số
pub(crate) fn smooth(p: &Plane, step: isize) -> Plane {
    let (w, h) = (p.w, p.h);
    if w == 0 || h == 0 {
        return Plane {
            w,
            h,
            data: Vec::new(),
        };
    }
    let [b0, b1, b2, b3, b4] = DenoiseConsts::B3;
    let s = step.unsigned_abs();
    let s2 = s.saturating_mul(2);

    let mut tmp = vec![0.0_f32; w * h];
    tmp.par_chunks_mut(w)
        .zip(p.data.par_chunks(w))
        .for_each(|(dst, row)| {
            let edge_tap = |x: usize| {
                b0 * row[mirror(x, -2 * step, w)]
                    + b1 * row[mirror(x, -step, w)]
                    + b2 * row[x]
                    + b3 * row[mirror(x, step, w)]
                    + b4 * row[mirror(x, 2 * step, w)]
            };
            if w > 2 * s2 {
                for (x, out) in dst[..s2].iter_mut().enumerate() {
                    *out = edge_tap(x);
                }
                for x in s2..w - s2 {
                    dst[x] = b0 * row[x - s2]
                        + b1 * row[x - s]
                        + b2 * row[x]
                        + b3 * row[x + s]
                        + b4 * row[x + s2];
                }
                for x in w - s2..w {
                    dst[x] = edge_tap(x);
                }
            } else {
                for (x, out) in dst.iter_mut().enumerate() {
                    *out = edge_tap(x);
                }
            }
        });

    let mut out = vec![0.0_f32; w * h];
    out.par_chunks_mut(w).enumerate().for_each(|(y, dst)| {
        let r0 = &tmp[mirror(y, -2 * step, h) * w..][..w];
        let r1 = &tmp[mirror(y, -step, h) * w..][..w];
        let r2 = &tmp[y * w..][..w];
        let r3 = &tmp[mirror(y, step, h) * w..][..w];
        let r4 = &tmp[mirror(y, 2 * step, h) * w..][..w];
        for x in 0..w {
            dst[x] = b0 * r0[x] + b1 * r1[x] + b2 * r2[x] + b3 * r3[x] + b4 * r4[x];
        }
    });
    Plane { w, h, data: out }
}

fn zip(a: &Plane, b: &Plane, f: impl Fn(f32, f32) -> f32 + Sync) -> Plane {
    Plane {
        w: a.w,
        h: a.h,
        data: a
            .data
            .par_iter()
            .zip(&b.data)
            .map(|(&a, &b)| f(a, b))
            .collect(),
    }
}

/// Phân rã à trous `scales` thang (giãn `2^(j−1)`): trả `(w_1..w_J, c_J)` (REQ-P09-02).
#[must_use]
pub fn decompose(p: &Plane, scales: usize) -> (Vec<Plane>, Plane) {
    let mut c = p.clone();
    let details = (0..scales)
        .map(|j| {
            let next = smooth(&c, 1 << j);
            let w = zip(&c, &next, |a, b| a - b);
            c = next;
            w
        })
        .collect();
    (details, c)
}

/// Tái tạo `c_J + Σ w_j`.
#[must_use]
pub fn reconstruct(details: &[Plane], residual: &Plane) -> Plane {
    details
        .iter()
        .rev() // thô → mịn: mỗi bước dựng lại c_{j−1}, ít sai số làm tròn nhất
        .fold(residual.clone(), |acc, w| zip(&acc, w, |a, b| a + b))
}

#[cfg(test)]
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::float_cmp // giá trị biểu diễn chính xác trong f32
)]
mod tests {
    use super::*;

    /// splitmix64 → [0, 1), tất định.
    fn uniform(seed: &mut u64) -> f64 {
        *seed = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = *seed;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 11) as f64 / (1_u64 << 53) as f64
    }

    // TC-UNIT-DET-001: phân rã + co bằng 0 + tái tạo = đầu vào (≤ 1e-6), có giá trị âm.
    #[test]
    fn identity_when_shrink_is_zero() {
        let n = 512;
        let mut seed = 1;
        let img: Vec<[f32; 3]> = (0..n * n)
            .map(|_| std::array::from_fn(|_| (uniform(&mut seed) * 1.1 - 0.1) as f32))
            .collect();
        for d in [[2.1, 1.0, 1.6], [0.4, 1.0, 3.5], [0.0, -1.0, f32::NAN]] {
            // (T = 0) và (r = 1) đều là co bằng 0.
            for (t, r) in [(0.0, 0.0), (0.5, 1.0)] {
                let opp: Vec<[f32; 3]> = img.iter().map(|&x| to_opp(x, d)).collect();
                let ch: [Plane; 3] = std::array::from_fn(|c| {
                    let p = Plane::from_fn(n, n, |x, y| opp[y * n + x][c]);
                    let (w, res) = decompose(&p, DenoiseConsts::SCALES);
                    let w: Vec<Plane> = w.iter().map(|w| w.map(|v| shrink(v, t, r))).collect();
                    reconstruct(&w, &res)
                });
                for (i, x) in img.iter().enumerate() {
                    let out = from_opp(std::array::from_fn(|c| ch[c].data[i]), d);
                    for c in 0..3 {
                        let err = (out[c] - x[c]).abs() / x[c].abs().max(1.0);
                        assert!(err <= 1e-6, "d={d:?} px={i} c={c}: {} vs {}", out[c], x[c]);
                    }
                }
            }
        }
    }

    // TC-UNIT-DET-001: biến đổi đối lập trực chuẩn, O·Oᵀ = I.
    #[test]
    fn opponent_matrix_is_orthonormal() {
        let d = [1.0; 3];
        // Cột k của O = ảnh của vector cơ sở e_k.
        let cols: [[f32; 3]; 3] =
            std::array::from_fn(|k| to_opp(std::array::from_fn(|c| f32::from(c == k)), d));
        for i in 0..3 {
            for j in 0..3 {
                let dot: f32 = cols.iter().map(|col| col[i] * col[j]).sum();
                assert!((dot - f32::from(i == j)).abs() <= 1e-7, "({i},{j}) = {dot}");
            }
        }
    }

    // TC-UNIT-DET-001: η_j đo bằng Monte Carlo (nhiễu trắng đơn vị) khớp hằng ± 2 %.
    #[test]
    fn eta_matches_monte_carlo() {
        let n = 2048;
        let mut seed = 7;
        let data = (0..n * n)
            .map(|_| {
                // Box–Muller
                let r = (-2.0 * (1.0 - uniform(&mut seed)).ln()).sqrt();
                (r * (std::f64::consts::TAU * uniform(&mut seed)).cos()) as f32
            })
            .collect();
        let (w, _) = decompose(&Plane { w: n, h: n, data }, DenoiseConsts::SCALES);
        let m = DenoiseConsts::HALO_PX as usize;
        for (j, (w, eta)) in w.iter().zip(DenoiseConsts::ETA).enumerate() {
            let inner = w.crop(m, m, n - 2 * m, n - 2 * m);
            let ss: f64 = inner
                .data
                .iter()
                .map(|&v| f64::from(v) * f64::from(v))
                .sum();
            let std = (ss / inner.data.len() as f64).sqrt();
            let rel = std / f64::from(eta) - 1.0;
            assert!(rel.abs() <= 0.02, "thang {}: {std} vs {eta}", j + 1);
        }
    }

    // TC-UNIT-DET-001 (CHG-0055): η của 6 thang = chuẩn L2 của đáp ứng xung, không cần ngẫu nhiên.
    #[test]
    fn eta_matches_impulse_response() {
        let m = DenoiseConsts::HALO_PX as usize;
        let mut p = Plane::new(2 * m + 1, 2 * m + 1, 0.0);
        p.data[m * p.w + m] = 1.0;
        let (w, _) = decompose(&p, DenoiseConsts::SCALES_C);
        for (j, (w, eta)) in w.iter().zip(DenoiseConsts::ETA).enumerate() {
            let norm = w.data.iter().map(|&v| f64::from(v).powi(2)).sum::<f64>();
            let rel = norm.sqrt() / f64::from(eta) - 1.0;
            assert!(
                rel.abs() <= 0.02,
                "thang {}: {} vs {eta}",
                j + 1,
                norm.sqrt()
            );
        }
    }

    // TC-UNIT-DET-001: biên phản xạ không lặp mép, kể cả khi giãn lớn hơn ảnh.
    #[test]
    fn mirror_border() {
        let p = Plane {
            w: 3,
            h: 1,
            data: vec![16.0, 0.0, 0.0],
        };
        let (_, c1) = decompose(&p, 1);
        // x=0: taps -2..2 → [2,1,0,1,2] ⇒ 16·6/16; x=2: [0,1,2,1,0] ⇒ 16·(1+1)/16.
        assert_eq!(c1.data, vec![6.0, 4.0, 2.0]);
        let flat = Plane::new(3, 2, 0.25);
        let (w, res) = decompose(&flat, DenoiseConsts::SCALES);
        assert_eq!(res, flat);
        assert!(w.iter().all(|w| w.data.iter().all(|&v| v == 0.0)));
    }

    // TC-UNIT-DET-001: shrink liên tục; NaN/Inf → 0 (REQ-P09-15).
    #[test]
    fn shrink_and_sanitize() {
        assert_eq!(shrink(0.5, 1.0, 0.25), 0.125); // |w| ≤ T ⇒ r·w
        assert_eq!(shrink(-3.0, 1.0, 0.25), -2.25); // |w| > T ⇒ giảm (1−r)T
        assert_eq!(shrink(3.0, 1.0, 0.0), 2.0);
        let d = [2.0, 1.0, 1.5];
        let bad = to_opp([f32::NAN, f32::INFINITY, f32::NEG_INFINITY], d);
        assert_eq!(bad, [0.0; 3]);
    }
}
