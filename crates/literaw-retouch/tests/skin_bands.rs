#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]

#[path = "../../literaw-testkit/tests/fixtures/syn_skin/bands.rs"]
mod syn_skin;

use literaw_retouch::skin::{
    bands::{decompose, prepare_roi},
    gauss::{fine_gaussian, normalized_gaussian},
    stats::robust_sigma,
};

fn energy(band: &[f32], support: &[f32]) -> f64 {
    let weighted_sum: f64 = band
        .iter()
        .zip(support)
        .map(|(&x, &s)| f64::from(s) * f64::from(x).powi(2))
        .sum();
    weighted_sum / support.iter().map(|&s| f64::from(s)).sum::<f64>()
}

// TC-UNIT-SKIN-001
#[test]
fn skin_bands_reconstruct_and_agree_across_resolutions() {
    // The same face crop in 6000×4000 and 9600×6400 renders. Surrounding pixels
    // have zero support and so contribute no samples to either blur.
    let measure = |size, face_width| {
        let (l, support) = syn_skin::sample(size, size, face_width, 2026);
        let bands = decompose(&l, &support, size, size, face_width, 1.0);
        let error = l
            .iter()
            .zip(&bands.p)
            .zip(&bands.t)
            .zip(&bands.m)
            .zip(&bands.c)
            .map(|((((&l, &p), &t), &m), &c)| ((p + t + m + c) - l).abs())
            .fold(0.0, f32::max);
        assert!(error <= 1e-6, "reconstruction error {error}");
        [&bands.p, &bands.t, &bands.m].map(|band| energy(band, &support))
    };
    let small = measure(640, 480.0);
    let large = measure(1024, 768.0);
    let differences = std::array::from_fn::<_, 3, _>(|i| (large[i] / small[i] - 1.0).abs());
    eprintln!("relative band energy differences (P/T/M) = {differences:?}");
    for (band, relative) in ["P", "T", "M"].into_iter().zip(differences) {
        assert!(relative <= 0.03, "{band} energy difference {relative:.6}");
    }
}

// TC-UNIT-SKIN-002
#[test]
fn gaussian_excludes_outside_support_and_keeps_fine_band_finite() {
    let (width, height) = (103, 79);
    let (mut l, support) = syn_skin::sample(width, height, 70.0, 17);
    for (value, &weight) in l.iter_mut().zip(&support) {
        if weight == 0.0 {
            *value = 0.0;
        }
    }
    let changed: Vec<_> = l
        .iter()
        .zip(&support)
        .map(|(&v, &s)| if s > 0.0 { v } else { 10.0 })
        .collect();
    for blur in [fine_gaussian, normalized_gaussian] {
        for sigma in [0.05, 4.0, 4.01, 16.0, 200.0] {
            let baseline = blur(&l, &support, width, height, sigma);
            let result = blur(&changed, &support, width, height, sigma);
            assert!(
                baseline
                    .iter()
                    .zip(result)
                    .zip(&support)
                    .all(|((&a, b), &s)| s == 0.0 || (a - b).abs() <= 1e-5),
                "leak at sigma {sigma}"
            );
        }
    }

    let mut impulse = [0.0; 61];
    impulse[30] = 1.0;
    let fine = fine_gaussian(&impulse, &[1.0; 61], 61, 1, 6.0);
    assert!(fine[12] > 0.0 && fine[48] > 0.0);
    assert_eq!(fine[11].to_bits(), 0);
    assert_eq!(fine[49].to_bits(), 0);
    let empty = normalized_gaussian(&l, &vec![0.0; l.len()], width, height, 16.0);
    assert!(empty.iter().all(|x| x.to_bits() == 0));
}

fn impulse_metrics(sigma: f32, center: u32, length: u32) -> (f64, f64, f64) {
    let mut impulse = vec![0.0; length as usize];
    impulse[center as usize] = 1.0;
    let actual = normalized_gaussian(&impulse, &vec![1.0; impulse.len()], length, 1, sigma);

    let weight = |distance| (-0.5 * (f64::from(distance) / f64::from(sigma)).powi(2)).exp();
    let mut energy_g = 0.0;
    let mut energy_h = 0.0;
    let mut overlap = 0.0;
    // Normalize the direct Gaussian on the available support at each sample.
    let weights: Vec<_> = (0..length).map(weight).collect();
    let mut den = weights.iter().sum::<f64>();
    for (i, h) in (0..length).zip(actual) {
        let g = weights[i.abs_diff(center) as usize] / den;
        let h = f64::from(h);
        energy_g += g * g;
        energy_h += h * h;
        overlap += h * g;
        den += weights[(i + 1).min(length - 1) as usize] - weights[(length - i - 1) as usize];
    }
    (energy_g, energy_h, overlap)
}

// TC-UNIT-SKIN-002
#[test]
fn recursive_gaussian_matches_both_impulse_energy_limits() {
    let mut maxima = [0.0_f64; 2];
    let sigmas = (0..=784)
        .map(|i| 4.001 + 0.25 * i as f32)
        .chain([200.0, 256.0, 512.0]);
    for sigma in sigmas {
        let length = ((24.0 * sigma).ceil() as u32) | 1;
        // Same impulse along each axis; the 2-D response is their outer product.
        for center in [length / 2, 0, sigma.round() as u32] {
            let (g, h, overlap) = impulse_metrics(sigma, center, length);
            let delta = ((h / g).powi(2) - 1.0).abs();
            let residual = (h * h + g * g - 2.0 * overlap * overlap) / (g * g);
            maxima[0] = maxima[0].max(delta);
            maxima[1] = maxima[1].max(residual);
            assert!(
                delta <= 0.01 && residual <= 0.01,
                "sigma {sigma}, center {center}: delta={delta:.6}, residual={residual:.6}"
            );
            if sigma.to_bits() == 200.0_f32.to_bits() {
                eprintln!(
                    "sigma 200 center {center}: energy error {:.6}%, residual {:.6}%",
                    delta * 100.0,
                    residual * 100.0
                );
            }
        }
    }
    eprintln!(
        "maximum energy error {:.6}%, residual {:.6}%",
        maxima[0] * 100.0,
        maxima[1] * 100.0
    );
}

// TC-UNIT-SKIN-001
#[test]
fn canonical_roi_preserves_scale_and_masked_values() {
    let (w, h) = (1600, 9);
    let mut l = vec![10.0; (w * h) as usize];
    let mut support = vec![0.0; l.len()];
    for y in 2..7 {
        for x in 150..1450 {
            let i = (y * w + x) as usize;
            l[i] = 0.625;
            support[i] = 1.0;
        }
    }
    let roi = prepare_roi(&l, &support, w, h, 400.0).unwrap();
    assert_eq!(
        (roi.x, roi.y, roi.source_width, roi.source_height),
        (54, 0, 1492, 9)
    );
    assert_eq!((roi.width, roi.height), (1024, 7));
    assert!((roi.face_width - 400.0 * 1024.0 / 1492.0).abs() <= 1e-4);
    assert!(roi.support.iter().any(|&s| s > 0.0 && s < 1.0));
    for (&value, &weight) in roi.luminance.iter().zip(&roi.support) {
        assert!(weight == 0.0 || (value - 0.625).abs() <= 1e-7);
    }
    assert!(prepare_roi(&l, &vec![0.0; l.len()], w, h, 400.0).is_none());
}

// TC-UNIT-SKIN-001
#[test]
fn histogram_mad_respects_support_and_even_medians() {
    let samples = [0.0, 1.0, 2.0, 3.0, -1000.0];
    let sigma = robust_sigma(&samples, &[1.0, 1.0, 1.0, 0.5, 0.49]);
    assert!((sigma - 1.4826).abs() < 0.002, "{sigma}");
    assert_eq!(robust_sigma(&samples, &[0.0; 5]).to_bits(), 0);
    assert_eq!(robust_sigma(&[0.25; 3], &[1.0; 3]).to_bits(), 0);
}
