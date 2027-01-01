//! N04N — ước lượng mô hình nhiễu Poisson-Gauss `σ_c²(μ) = a_c·μ + b_c` từ ảnh
//! (SPEC-P09 plan §2.4, REQ-P09-03).
//!
//! Clean-room: Foi, Trimeche, Katkovnik & Egiazarian 2008 (mô hình Poisson-Gauss);
//! Starck & Murtagh 2002 (η₁ của à trous B3).

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

use super::atrous::decompose;
use super::{DENOISE_IMPL, DenoiseConsts, NoiseModel};
use crate::ops::pyramid::Plane;
use crate::pyramid::LinearImage;

/// Viền bỏ qua khi lấy mẫu = bán kính của c₂ (2 + 4 px); biên mirror làm méo w₁ và c₂.
const MARGIN: usize = 6;

/// σ của nhiễu Gauss từ phân vị 25 % của |w₁| (plan §2.4 bước 3).
fn sigma_from_q25(q: f32) -> f64 {
    f64::from(q) / f64::from(DenoiseConsts::Q25_HALF_NORMAL * DenoiseConsts::ETA[0])
}

/// Phân vị 25 % (phần tử thứ ⌊n/4⌋ sau sắp xếp); rỗng ⇒ 0.
fn q25(v: &mut [f32]) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    let k = v.len() / 4;
    *v.select_nth_unstable_by(k, f32::total_cmp).1
}

/// Bình phương tối thiểu có trọng số `y ≈ a·x + b` với `a, b ≥ 0` (NNLS 2 biến).
/// `pts` = `(x, y, trọng số)`, `y ≥ 0`. Lấy nghiệm khả thi có sai số nhỏ nhất trong 4 trường hợp:
/// không ràng buộc, `a = 0`, `b = 0`, `a = b = 0`.
fn nnls2(pts: &[(f64, f64, f64)]) -> (f64, f64) {
    let (mut sw, mut sx, mut sy, mut sxx, mut sxy) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for &(x, y, n) in pts {
        sw += n;
        sx += n * x;
        sy += n * y;
        sxx += n * x * x;
        sxy += n * x * y;
    }
    let cost = |&(a, b): &(f64, f64)| -> f64 {
        pts.iter()
            .map(|&(x, y, n)| n * (y - a * x - b).powi(2))
            .sum()
    };
    let mut cands = vec![(0.0, 0.0)];
    if sw > 0.0 {
        cands.push((0.0, (sy / sw).max(0.0)));
    }
    if sxx > 0.0 {
        cands.push(((sxy / sxx).max(0.0), 0.0));
    }
    let det = sw * sxx - sx * sx;
    if det > 0.0 {
        let a = (sw * sxy - sx * sy) / det;
        let b = (sxx * sy - sx * sxy) / det;
        if a >= 0.0 && b >= 0.0 {
            cands.push((a, b));
        }
    }
    cands
        .into_iter()
        .min_by(|p, q| cost(p).total_cmp(&cost(q)))
        .unwrap_or((0.0, 0.0))
}

/// Ước lượng `NoiseModel` trên camera RGB tuyến tính (trước WB) của L0, **đã cắt** crop trung tâm
/// 50 % × 50 % (plan §2.4 bước 1); lấy mẫu bước 2, 32 bin đều theo `√μ` (CHG-0063). Ảnh phẳng /
/// clip toàn phần / quá nhỏ ⇒ fallback `a = 0`, không lỗi. `wb` (= `d_c`) chỉ được lưu kèm mô hình.
#[must_use]
#[allow(
    clippy::cast_possible_truncation, // f64 → f32 kết quả; bin ∈ [0, EST_BINS)
    clippy::cast_sign_loss,           // μ ≥ 0 khi tính bin
    clippy::cast_precision_loss       // đếm mẫu → f64
)]
pub fn estimate_noise(
    rgb_l0_crop: &[[f32; 3]],
    w: u32,
    h: u32,
    white: f32,
    wb: [f32; 3],
) -> NoiseModel {
    let (w, h) = (w as usize, h as usize);
    // Kích thước không khớp dữ liệu ⇒ coi như không có mẫu (fallback) thay vì panic.
    let (w, h) = if rgb_l0_crop.len() == w * h {
        (w, h)
    } else {
        (0, 0)
    };
    let thr = DenoiseConsts::EST_CLIP_FRAC * white;
    let bins = DenoiseConsts::EST_BINS;
    // (w₁, c₂) mỗi kênh.
    let dec: [(Plane, Plane); 3] = std::array::from_fn(|c| {
        let plane = Plane::from_fn(w, h, |x, y| {
            let v = rgb_l0_crop[y * w + x][c];
            if v.is_finite() { v } else { 0.0 }
        });
        let (mut details, c2) = decompose(&plane, 2);
        (details.swap_remove(0), c2)
    });
    // Clip xét trên trung bình cục bộ c₂ của mọi kênh, không trên giá trị nhiễu của pixel:
    // loại theo giá trị nhiễu cắt mất đuôi dương ⇒ σ gần clip bị ước lượng thấp.
    let keep = |x: usize, y: usize| {
        rgb_l0_crop[y * w + x].iter().all(|v| v.is_finite())
            && dec.iter().all(|(_, c2)| (0.0..thr).contains(&c2.at(x, y)))
    };

    let mut model = NoiseModel {
        a: [0.0; 3],
        b: [0.0; 3],
        wb,
        valid_bins: [0; 3],
        fallback: false,
        impl_version: DENOISE_IMPL.to_string(),
    };
    for (c, (w1, c2)) in dec.iter().enumerate() {
        let mut per_bin: Vec<Vec<f32>> = vec![Vec::new(); bins];
        let mut mu_sum = vec![0.0_f64; bins];
        let mut all = Vec::new();
        for y in (MARGIN..h.saturating_sub(MARGIN)).step_by(2) {
            for x in (MARGIN..w.saturating_sub(MARGIN)).step_by(2) {
                if !keep(x, y) {
                    continue;
                }
                let mu = c2.at(x, y);
                let s = w1.at(x, y).abs();
                let bin = (((mu / thr).sqrt() * bins as f32) as usize).min(bins - 1);
                per_bin[bin].push(s);
                mu_sum[bin] += f64::from(mu);
                all.push(s);
            }
        }
        let pts: Vec<(f64, f64, f64)> = per_bin
            .iter_mut()
            .zip(&mu_sum)
            .filter(|(v, _)| v.len() >= DenoiseConsts::EST_MIN_SAMPLES)
            .map(|(v, &sum)| {
                let n = v.len() as f64;
                (sum / n, sigma_from_q25(q25(v)).powi(2), n)
            })
            .collect();
        model.valid_bins[c] = u8::try_from(pts.len()).unwrap_or(u8::MAX);
        let (a, b) = if pts.len() >= DenoiseConsts::EST_MIN_BINS {
            nnls2(&pts)
        } else {
            model.fallback = true;
            (0.0, sigma_from_q25(q25(&mut all)).powi(2))
        };
        model.a[c] = a as f32;
        model.b[c] = b as f32;
    }
    model
}

/// Cache mô hình nhiễu theo `(source hash, impl_version)` (REQ-P09-03).
#[derive(Debug, Default)]
pub struct NoiseModelCache(HashMap<([u8; 32], &'static str), NoiseModel>);

impl NoiseModelCache {
    /// Trả mô hình đã cache cho `source`, hoặc gọi `estimate` một lần rồi lưu.
    pub fn get_or_estimate(
        &mut self,
        source: [u8; 32],
        estimate: impl FnOnce() -> NoiseModel,
    ) -> &NoiseModel {
        self.0
            .entry((source, DENOISE_IMPL))
            .or_insert_with(estimate)
    }
}

fn l0_models() -> MutexGuard<'static, NoiseModelCache> {
    static MODELS: LazyLock<Mutex<NoiseModelCache>> = LazyLock::new(Mutex::default);
    MODELS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Returns the in-memory model for an N04 L0 seed, if it has already been estimated.
#[must_use]
pub fn cached_l0_noise(seed: [u8; 32]) -> Option<NoiseModel> {
    l0_models().0.get(&(seed, DENOISE_IMPL)).cloned()
}

/// Estimates noise from the normalized camera RGB in the central 50% × 50% of L0.
/// Preview and export share the result. Only the model survives in the cache.
#[must_use]
pub fn estimate_l0_noise(seed: [u8; 32], l0: &LinearImage, wb: [f32; 3]) -> NoiseModel {
    let mut models = l0_models();
    if let Some(model) = models.0.get(&(seed, DENOISE_IMPL)) {
        return model.clone();
    }
    if models.0.len() >= 128 {
        models.0.clear();
    }
    models
        .get_or_estimate(seed, || {
            let _span = tracing::debug_span!("noise.estimate").entered();
            let (w, h) = (l0.w / 2, l0.h / 2);
            let (left, top) = (((l0.w - w) / 2) as usize, ((l0.h - h) / 2) as usize);
            let mut crop = Vec::with_capacity(w as usize * h as usize);
            for y in top..top + h as usize {
                let from = y * l0.w as usize + left;
                let Some(row) = l0.data.get(from..from + w as usize) else {
                    return estimate_noise(&[], 0, 0, 1.0, wb);
                };
                crop.extend(row.iter().map(|&[r, g, b, _]| [r, g, b]));
            }
            estimate_noise(&crop, w, h, 1.0, wb)
        })
        .clone()
}

#[cfg(test)]
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::needless_range_loop, // c đánh chỉ số nhiều mảng song song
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

    fn gauss(seed: &mut u64) -> f64 {
        let r = (-2.0 * (1.0 - uniform(seed)).ln()).sqrt();
        r * (std::f64::consts::TAU * uniform(seed)).cos()
    }

    const W: usize = 1024;
    const H: usize = 512;

    /// SYN-NOISE tối giản: dốc ngang μ ∈ [0,02; 0,9] + nhiễu Poisson-Gauss xấp xỉ chuẩn
    /// phương sai `a·μ + b` (Foi 2008), độc lập từng kênh, cắt ở white = 1 như cảm biến.
    /// Ảnh đầy đủ: `tools/dev/syn_noise.py`.
    fn syn_noise(a: f64, b: f64, seed: u64) -> Vec<[f32; 3]> {
        let mut seed = seed;
        (0..W * H)
            .map(|i| {
                let mu = 0.02 + 0.88 * (i % W) as f64 / (W - 1) as f64;
                std::array::from_fn(|_| {
                    ((mu + (a * mu + b).sqrt() * gauss(&mut seed)) as f32).min(1.0)
                })
            })
            .collect()
    }

    /// 5 mức ISO mô phỏng (a, b) ~ ISO 400 … 12800, đơn vị chuẩn hóa white = 1.
    const ISO_AB: [(f64, f64); 5] = [
        (1e-4, 2e-7),
        (3e-4, 1e-6),
        (1e-3, 4e-6),
        (3e-3, 1.6e-5),
        (8e-3, 6e-5),
    ];

    fn sigma(m: &NoiseModel, c: usize, mu: f64) -> f64 {
        (f64::from(m.a[c]) * mu + f64::from(m.b[c])).sqrt()
    }

    // TC-UNIT-DET-002: SYN-NOISE 5 mức ISO, σ(μ) lệch ≤ 15 % tại 5 mức μ; σ tăng đơn điệu theo ISO.
    #[test]
    fn recovers_poisson_gauss_on_syn_noise() {
        let mut prev = [0.0; 3];
        for (k, &(a, b)) in ISO_AB.iter().enumerate() {
            let img = syn_noise(a, b, 100 + k as u64);
            let m = estimate_noise(&img, W as u32, H as u32, 1.0, [2.0, 1.0, 1.5]);
            assert!(!m.fallback, "ISO#{k}: {m:?}");
            assert_eq!(m.impl_version, DENOISE_IMPL);
            assert_eq!(m.wb, [2.0, 1.0, 1.5]);
            for c in 0..3 {
                assert!(m.a[c] >= 0.0 && m.b[c] >= 0.0);
                assert!(usize::from(m.valid_bins[c]) >= DenoiseConsts::EST_MIN_BINS);
                for mu in [0.05, 0.2, 0.4, 0.6, 0.85] {
                    let rel = sigma(&m, c, mu) / (a * mu + b).sqrt() - 1.0;
                    assert!(
                        rel.abs() <= 0.15,
                        "ISO#{k} c={c} μ={mu}: lệch {rel:.3} {m:?}"
                    );
                }
                let s = sigma(&m, c, 0.4);
                assert!(s > prev[c], "σ phải tăng theo ISO (c={c})");
                prev[c] = s;
            }
        }
    }

    // TC-UNIT-DET-002: ảnh phẳng toàn phần / clip toàn phần / NaN / quá nhỏ ⇒ fallback, không lỗi.
    #[test]
    fn degenerate_inputs_fall_back() {
        let flat = vec![[0.3_f32; 3]; 256 * 256];
        let clip = vec![[1.0_f32; 3]; 256 * 256];
        let nan = vec![[f32::NAN; 3]; 256 * 256];
        for (name, img, w, h) in [
            ("flat", &flat, 256, 256),
            ("clip", &clip, 256, 256),
            ("nan", &nan, 256, 256),
            ("tiny", &flat, 4, 4), // len không khớp ⇒ coi như rỗng
            ("tiny-ok", &flat[..9].to_vec(), 3, 3),
        ] {
            let m = estimate_noise(img, w, h, 1.0, [1.0; 3]);
            assert!(m.fallback, "{name}");
            assert_eq!(m.a, [0.0; 3], "{name}");
            assert_eq!(m.b, [0.0; 3], "{name}"); // không có nhiễu / không có mẫu
        }
    }

    // TC-UNIT-DET-002: < 4 bin hợp lệ ⇒ a = 0, b = (Q25 toàn cục/(0,3186·η₁))².
    #[test]
    fn fallback_uses_global_q25() {
        let (n, s) = (256_usize, 0.01);
        let mut seed = 3;
        let img: Vec<[f32; 3]> = (0..n * n)
            .map(|_| std::array::from_fn(|_| (0.5 + s * gauss(&mut seed)) as f32))
            .collect();
        let m = estimate_noise(&img, n as u32, n as u32, 1.0, [1.0; 3]);
        assert!(m.fallback);
        for c in 0..3 {
            assert_eq!(m.a[c], 0.0);
            let rel = f64::from(m.b[c]).sqrt() / s - 1.0;
            assert!(rel.abs() <= 0.05, "c={c}: {rel}");
        }
    }

    // TC-UNIT-DET-002: NNLS 2 biến giữ a, b ≥ 0.
    #[test]
    fn nnls_respects_bounds() {
        let line = |a: f64, b: f64| -> Vec<(f64, f64, f64)> {
            (1..=5)
                .map(|i| f64::from(i) * 0.1)
                .map(|x| (x, (a * x + b).max(0.0), 1.0))
                .collect()
        };
        let (a, b) = nnls2(&line(2.0, 0.5));
        assert!((a - 2.0).abs() < 1e-9 && (b - 0.5).abs() < 1e-9);
        let (a, b) = nnls2(&line(2.0, -0.1)); // chặn âm ⇒ b = 0
        assert!(a > 0.0 && b == 0.0);
        let (a, b) = nnls2(&line(-1.0, 1.0)); // dốc âm ⇒ a = 0, b = trung bình
        assert!(a == 0.0 && (b - 0.7).abs() < 1e-9);
        assert_eq!(nnls2(&[]), (0.0, 0.0));
    }

    // TC-UNIT-DET-002 (CHG-0063): ảnh tối và ảnh sáng không bị fallback với bin theo √μ,
    // σ(μ) lệch ≤ 15 % ở cả 5 mức ISO 400–12800.
    #[test]
    fn recovers_poisson_gauss_on_dark_and_bright_frames() {
        let ramp = |lo: f64, hi: f64, a: f64, b: f64, mut seed: u64| -> Vec<[f32; 3]> {
            (0..W * H)
                .map(|i| {
                    let mu = lo + (hi - lo) * (i % W) as f64 / (W - 1) as f64;
                    std::array::from_fn(|_| {
                        ((mu + (a * mu + b).sqrt() * gauss(&mut seed)) as f32).min(1.0)
                    })
                })
                .collect()
        };
        let cases: [(&str, f64, f64, [f64; 3]); 3] = [
            ("dark_004", 0.004, 0.034, [0.006, 0.018, 0.032]),
            ("dark_012", 0.012, 0.102, [0.015, 0.055, 0.095]),
            ("bright", 0.50, 0.90, [0.55, 0.70, 0.85]),
        ];
        for (name, lo, hi, probes) in cases {
            for (k, &(a, b)) in ISO_AB.iter().enumerate() {
                let img = ramp(lo, hi, a, b, 200 + k as u64);
                let m = estimate_noise(&img, W as u32, H as u32, 1.0, [2.0, 1.0, 1.5]);
                assert!(!m.fallback, "{name} ISO#{k}: {m:?}");
                for c in 0..3 {
                    assert!(
                        usize::from(m.valid_bins[c]) >= DenoiseConsts::EST_MIN_BINS,
                        "{name} ISO#{k} c={c}: {m:?}"
                    );
                    for mu in probes {
                        let rel = sigma(&m, c, mu) / (a * mu + b).sqrt() - 1.0;
                        assert!(
                            rel.abs() <= 0.15,
                            "{name} ISO#{k} c={c} μ={mu}: lệch {rel:.3} {m:?}"
                        );
                    }
                }
            }
        }
    }

    // TC-UNIT-DET-002: cache theo (source hash, impl_version) — chỉ ước lượng một lần mỗi nguồn,
    // và mục cache của impl_version cũ không khớp sau khi nâng DENOISE_IMPL (CHG-0063).
    #[test]
    fn cache_estimates_once_per_source() {
        let mut cache = NoiseModelCache::default();
        let mut calls = 0;
        let mk = |b: f32, ver: &str| NoiseModel {
            a: [0.0; 3],
            b: [b; 3],
            wb: [1.0; 3],
            valid_bins: [0; 3],
            fallback: true,
            impl_version: ver.to_string(),
        };
        // Mục cũ từ dn-v1.2 không được hit khi DENOISE_IMPL đã nâng lên dn-v1.3.
        assert_eq!(DENOISE_IMPL, "dn-v1.3");
        cache.0.insert(([1; 32], "dn-v1.2"), mk(9.0, "dn-v1.2"));
        for _ in 0..3 {
            let m = cache.get_or_estimate([1; 32], || {
                calls += 1;
                mk(1.0, DENOISE_IMPL)
            });
            assert_eq!(m.b, [1.0; 3]);
            assert_eq!(m.impl_version, DENOISE_IMPL);
        }
        assert_eq!(
            cache.get_or_estimate([2; 32], || mk(2.0, DENOISE_IMPL)).b,
            [2.0; 3]
        );
        assert_eq!(calls, 1);
    }

    // TC-UNIT-DET-002: production prep uses the center of L0 and reuses the
    // model for that N04 seed across callers, including a neutral-to-active edit.
    #[test]
    fn cached_l0_noise_uses_only_the_center_and_tracks_seed_changes() {
        let mut state = 478_u64;
        let crop: Vec<[f32; 3]> = (0..32 * 24)
            .map(|_| std::array::from_fn(|_| 0.2 + gauss(&mut state) as f32 * 0.02))
            .collect();
        let mut l0 = LinearImage {
            w: 64,
            h: 48,
            data: vec![[1.0; 4]; 64 * 48],
        };
        for (row, samples) in l0
            .data
            .chunks_exact_mut(64)
            .skip(12)
            .zip(crop.chunks_exact(32))
        {
            for (dst, &[r, g, b]) in row[16..48].iter_mut().zip(samples) {
                *dst = [r, g, b, 0.0];
            }
        }
        let wb = [1.8, 1.0, 1.4];
        let expected = estimate_noise(&crop, 32, 24, 1.0, wb);
        assert!(expected.b.iter().all(|&b| b > 0.0));
        assert_eq!(estimate_l0_noise([3; 32], &l0, wb), expected);
        l0.data.fill([1.0; 4]);
        assert_eq!(cached_l0_noise([3; 32]), Some(expected.clone()));
        assert_eq!(estimate_l0_noise([3; 32], &l0, wb), expected);
        assert_eq!(estimate_l0_noise([4; 32], &l0, wb).b, [0.0; 3]);
    }
}
