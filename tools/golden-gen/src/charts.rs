//! Deterministic linear-RGB charts in [0,1], row-major `n × n`.

// Sizes are tiny, so index casts are exact; chart values are f32 by design.
#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]

use std::f64::consts::TAU;

/// Grey image from a black/white predicate on centred coordinates, 4×4 supersampled.
fn coverage(n: usize, white: impl Fn(f64, f64) -> bool) -> Vec<[f32; 3]> {
    let half = n as f64 / 2.0;
    (0..n * n)
        .map(|i| {
            let hits = (0..16)
                .filter(|s| {
                    let x = (i % n) as f64 + (f64::from(s % 4) + 0.5) / 4.0 - half;
                    let y = (i / n) as f64 + (f64::from(s / 4) + 0.5) / 4.0 - half;
                    white(x, y)
                })
                .count();
            [hits as f32 / 16.0; 3]
        })
        .collect()
}

/// Siemens star with `spokes` white sectors.
#[must_use]
pub fn siemens_star(n: usize, spokes: u32) -> Vec<[f32; 3]> {
    coverage(n, |x, y| (f64::from(spokes) * y.atan2(x)).sin() > 0.0)
}

/// Zone plate whose local frequency reaches Nyquist at radius `n / 2`.
#[must_use]
pub fn zone_plate(n: usize) -> Vec<[f32; 3]> {
    let half = n as f64 / 2.0;
    (0..n * n)
        .map(|i| {
            let x = (i % n) as f64 + 0.5 - half;
            let y = (i / n) as f64 + 0.5 - half;
            let phase = TAU / 2.0 * (x * x + y * y) / n as f64;
            [(0.5 + 0.5 * phase.cos()) as f32; 3]
        })
        .collect()
}

/// Dark-left, bright-right edge through the centre, tilted `degrees` from vertical.
#[must_use]
pub fn slanted_edge(n: usize, degrees: f64) -> Vec<[f32; 3]> {
    let slope = degrees.to_radians().tan();
    let mut img = coverage(n, |x, y| x > y * slope);
    for p in &mut img {
        *p = [0.1 + 0.8 * p[0]; 3];
    }
    img
}

/// Uniform grey patch.
#[must_use]
pub fn flat_gray(n: usize, level: f32) -> Vec<[f32; 3]> {
    vec![[level; 3]; n * n]
}

/// Seeded Poisson-Gauss sensor noise for an ISO setting, independent per sample.
/// Values are not clipped.
///
/// Model (project choice): full scale holds `5_000_000 / iso` electrons, read noise 3 e⁻.
/// shortcut: shot noise is the Gaussian approximation of Poisson; sample true Poisson
/// if near-black charts are ever needed.
///
/// # Panics
/// If `iso` is 0.
pub fn add_noise(img: &mut [[f32; 3]], iso: u32, seed: u64) {
    assert!(iso > 0);
    let full_scale = 5_000_000.0 / f64::from(iso);
    let mut state = seed;
    // splitmix64, mapped to (0, 1].
    let mut uniform = move || {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        (((z ^ (z >> 31)) >> 11) + 1) as f64 / (1u64 << 53) as f64
    };
    for v in img.iter_mut().flatten() {
        let x = f64::from(*v);
        let sigma = (x.max(0.0) / full_scale + (3.0 / full_scale).powi(2)).sqrt();
        // Box-Muller.
        let normal = (-2.0 * uniform().ln()).sqrt() * (TAU * uniform()).cos();
        *v = (x + sigma * normal) as f32;
    }
}
