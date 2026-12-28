//! `skin_even` (AC-R03-02). Red until T-R03-05: replace the stand-in below with the real
//! function and drop `#[ignore]`.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::expect_used,
    clippy::unimplemented,
    unused_variables
)]

use literaw_color::{
    measure::{Mt0, delta_e_2000},
    oklab::OklabWork,
};
use literaw_retouch::{skin::gauss::normalized_gaussian, tone::SkinEvenParams};
use literaw_testkit::syn_tone::{DEFAULT_FACE_W, DEFAULT_SEED, SynTone, syn_tone};

/// Stand-in for `skin_even` on the fixture's Oklab planes (`w = face alpha`).
fn skin_even(t: &SynTone, params: &SkinEvenParams) -> Vec<[f32; 3]> {
    unimplemented!("T-R03-05: skin_even")
}

/// Mean ΔE00 between face regions with `L*` replaced by their common mean.
fn region_spread(t: &SynTone, lab: &[[f32; 3]]) -> f64 {
    let (ok, mt) = (OklabWork::new().expect("oklab"), Mt0::new().expect("mt0"));
    let means: Vec<[f64; 3]> = t
        .regions
        .iter()
        .map(|region| {
            let (mut sum, mut n) = ([0.0; 3], 0.0);
            for (p, _) in lab.iter().zip(region).filter(|&(_, &inside)| inside) {
                let work = ok.to_work(p.map(f64::from)).map(|c| c as f32);
                for (s, c) in sum.iter_mut().zip(mt.lab(work, 1.0)) {
                    *s += c;
                }
                n += 1.0;
            }
            sum.map(|s| s / n)
        })
        .collect();
    let l = means.iter().map(|m| m[0]).sum::<f64>() / means.len() as f64;
    let (mut total, mut pairs) = (0.0, 0.0);
    for (i, x) in means.iter().enumerate() {
        for y in &means[i + 1..] {
            total += delta_e_2000([l, x[1], x[2]], [l, y[1], y[2]]);
            pairs += 1.0;
        }
    }
    total / pairs
}

/// Standard deviation of the chroma band between `0.02 W_f` and `0.08 W_f` over the face.
fn mid_band_chroma_std(t: &SynTone, lab: &[[f32; 3]]) -> f64 {
    let chroma: Vec<f32> = lab.iter().map(|p| p[1].hypot(p[2])).collect();
    let blur =
        |sigma: f32| normalized_gaussian(&chroma, &t.face, t.width, t.height, sigma * t.face_w);
    let band: Vec<f64> = blur(0.02)
        .iter()
        .zip(blur(0.08))
        .zip(&t.face)
        .filter(|&(_, &a)| a >= 1.0)
        .map(|((fine, coarse), _)| f64::from(fine - coarse))
        .collect();
    let mean = band.iter().sum::<f64>() / band.len() as f64;
    (band.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / band.len() as f64).sqrt()
}

/// Mean `a` inside the flush ellipses minus the mean `a` of the rest of the face.
fn flush_amplitude(t: &SynTone, lab: &[[f32; 3]]) -> f64 {
    let mean = |want: bool| {
        let (mut sum, mut n) = (0.0, 0.0);
        for ((p, &f), &face) in lab.iter().zip(&t.flush).zip(&t.face) {
            if face >= 1.0 && (f > 0.0) == want {
                sum += f64::from(p[1]);
                n += 1.0;
            }
        }
        sum / n
    };
    mean(true) - mean(false)
}

// TC-UNIT-SKIN-072
#[test]
#[ignore = "T-R03-05: skin_even chưa hiện thực"]
fn evens_chroma_keeps_lightness_and_flush() {
    let params = SkinEvenParams {
        amount: 70,
        keep_flush: 40,
        body_match: 0,
    };
    for group in 0..4 {
        let t = syn_tone(group, DEFAULT_FACE_W, DEFAULT_SEED);
        let out = skin_even(&t, &params);
        assert_eq!(out.len(), t.lab.len());
        for (after, before) in out.iter().zip(&t.lab) {
            assert!((after[0] - before[0]).abs() <= 1e-6, "L changed");
        }
        assert!(region_spread(&t, &out) <= 0.7 * region_spread(&t, &t.lab));
        assert!(mid_band_chroma_std(&t, &out) <= 0.7 * mid_band_chroma_std(&t, &t.lab));
        assert!(flush_amplitude(&t, &out) >= 0.5 * flush_amplitude(&t, &t.lab));
    }
}
