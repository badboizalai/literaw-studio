// T-P05-02 — self-tests of the tone metrics (TC-GOLD-TONE-001, -003, -004).
#![allow(
    clippy::float_cmp,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation
)]
use literaw_testkit::tone_metrics::{angular_error_deg, halo, texture_energy};

// TC-GOLD-TONE-001
#[test]
fn angular_error_of_identical_vectors_is_zero() {
    for e in [[1.0, 1.0, 1.0], [0.47, 1.0, 0.81], [0.1, 0.2, 0.3]] {
        assert_eq!(angular_error_deg(e, e), 0.0);
        assert!(angular_error_deg(e, e.map(|v| v * 3.0)) < 1e-9);
    }
    let right = angular_error_deg([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    assert!((right - 90.0).abs() < 1e-12);
}

const W: usize = 512;
const H: usize = 16;

/// Signed distance to a vertical step in the middle of the image.
fn dist(x: usize, _y: usize) -> f64 {
    x as f64 + 0.5 - (W / 2) as f64
}

fn step(extra: impl Fn(f64) -> f32) -> Vec<f32> {
    (0..W * H)
        .map(|i| {
            let d = dist(i % W, i / W);
            (if d > 0.0 { 80.0 } else { 20.0 }) + extra(d)
        })
        .collect()
}

// TC-GOLD-TONE-003
#[test]
fn halo_of_untouched_ideal_step_is_zero() {
    assert_eq!(halo(&step(|_| 0.0), W, H, dist), 0.0);
}

// TC-GOLD-TONE-003
#[test]
fn halo_measures_a_5_lstar_overshoot_on_either_side() {
    let bright = step(|d| if (4.0..8.0).contains(&d) { 5.0 } else { 0.0 });
    let dark = step(|d| if (-8.0..-4.0).contains(&d) { -5.0 } else { 0.0 });
    for img in [bright, dark] {
        let got = halo(&img, W, H, dist);
        assert!((got - 5.0).abs() <= 0.1, "{got}");
    }
}

// TC-GOLD-TONE-004
#[test]
fn texture_energy_is_zero_when_flat_and_follows_amplitude_squared() {
    let n = 64;
    let mask = vec![true; n * n];
    assert!(texture_energy(&vec![0.5; n * n], n, n, 1.0, 4.0, &mask) < 1e-9);

    let stripes = |amp: f32| -> Vec<f32> {
        (0..n * n)
            .map(|i| if (i % n) / 3 % 2 == 0 { amp } else { -amp })
            .collect()
    };
    let e1 = texture_energy(&stripes(0.1), n, n, 1.0, 4.0, &mask);
    let e2 = texture_energy(&stripes(0.2), n, n, 1.0, 4.0, &mask);
    assert!(e1 > 1.0 && (e2 / e1 - 4.0).abs() < 1e-4, "{e1} {e2}");
    let none = vec![false; n * n];
    assert_eq!(texture_energy(&stripes(0.1), n, n, 1.0, 4.0, &none), 0.0);
}
