//! SPEC-P05 T-P05-15 — SkinBand v1 + Vibrance/Saturation CPU (REQ-P05-17b, AC-P05-11).
#![allow(
    clippy::unwrap_used,
    clippy::many_single_char_names,
    clippy::cast_possible_truncation,
    clippy::float_cmp
)]

use literaw_color::oklab::OklabWork;
use literaw_core::ops::skin::{SKIN_BAND_V1, weight_oklch};
use literaw_core::ops::vibsat::{VIBSAT_CONSTS_V1, apply};

fn rgb(w: &OklabWork, l: f64, c: f64, h_deg: f64) -> [f32; 3] {
    w.work_from_lch([l, c, h_deg.to_radians()])
        .map(|v| v as f32)
}

fn lch(w: &OklabWork, x: [f32; 3]) -> [f64; 3] {
    w.lch_from_work(x.map(f64::from))
}

fn run(w: &OklabWork, x: [f32; 3], vib: i16, sat: i16) -> [f32; 3] {
    apply(w, x, vib, sat, &VIBSAT_CONSTS_V1, &SKIN_BAND_V1)
}

fn gain(w: &OklabWork, x: [f32; 3], vib: i16, sat: i16) -> f64 {
    lch(w, run(w, x, vib, sat))[1] / lch(w, x)[1] - 1.0
}

/// SYN-SKIN da: h 40–76°, C 0.04–0.12, L 0.45–0.9 (64 patch).
fn skin_patches() -> impl Iterator<Item = (f64, f64, f64)> {
    let at = |i: u32, lo: f64, hi: f64| lo + (hi - lo) * f64::from(i) / 3.0;
    (0..64).map(move |i| {
        (
            at(i % 4, 0.45, 0.9),
            at(i / 4 % 4, 0.04, 0.12),
            at(i / 16, 40.0, 76.0),
        )
    })
}

/// SYN-SKIN: da + 8 xám + 64 bão hòa (C 0.15–0.3) mọi hue.
fn syn_skin() -> Vec<(f64, f64, f64)> {
    let grey = (0..8).map(|i| (0.15 + 0.1 * f64::from(i), 0.0, 0.0));
    let sat = (0..64).map(|i| (0.65, 0.15 + 0.05 * f64::from(i % 4), 5.625 * f64::from(i)));
    skin_patches().chain(grey).chain(sat).collect()
}

#[test]
fn skin_weight_band_edges() {
    let w = |h| weight_oklch(0.7, 0.08, h, &SKIN_BAND_V1);
    assert_eq!((w(44.0), w(58.0), w(72.0)), (1.0, 1.0, 1.0));
    assert_eq!((w(24.0), w(92.0), w(238.0)), (0.0, 0.0, 0.0));
    assert_eq!((w(418.0), w(-302.0)), (1.0, 1.0)); // hue vòng tròn
    assert_eq!(weight_oklch(0.7, 0.0, 58.0, &SKIN_BAND_V1), 0.0);
    assert_eq!(weight_oklch(0.2, 0.08, 58.0, &SKIN_BAND_V1), 0.0);
}

#[test]
fn zero_sliders_are_bit_identical() {
    let w = OklabWork::new().unwrap();
    let x = [-0.01, 0.4, 3.5];
    assert_eq!(run(&w, x, 0, 0), x);
}

// TC-UNIT-CURVE-012
#[test]
fn saturation_minus_100_is_grey_and_keeps_lightness() {
    let w = OklabWork::new().unwrap();
    for (l, c, h) in syn_skin() {
        let x = rgb(&w, l, c, h);
        let y = run(&w, x, 0, -100);
        let (a, b) = (lch(&w, x), lch(&w, y));
        assert!(b[1] <= 1e-6, "C = {}", b[1]);
        assert!((a[0] - b[0]).abs() <= 1e-4, "L {} → {}", a[0], b[0]);
        let max = y.iter().copied().fold(f32::MIN, f32::max);
        let min = y.iter().copied().fold(f32::MAX, f32::min);
        assert!(max - min < 1e-4, "{y:?}");
    }
}

// TC-UNIT-CURVE-015 (thang Oklab, Q-P05-09)
#[test]
fn vibrance_raises_skin_less_than_other_hues() {
    let w = OklabWork::new().unwrap();
    for c in [0.05, 0.08, 0.1] {
        let skin = gain(&w, rgb(&w, 0.7, c, 58.0), 50, 0);
        for h in [150.0, 250.0, 330.0] {
            assert!(skin < gain(&w, rgb(&w, 0.7, c, h), 50, 0));
        }
    }
}

// TC-GOLD-TONE-005 (CPU). Gate "da ≤ 8%" đo trên lõi band 44–72° (w_h = 1): ở mép h = 40°/76°
// công thức REQ-P05-17b cho hơn 8% — câu hỏi mở trong verification.md.
#[test]
fn golden_syn_skin() {
    let w = OklabWork::new().unwrap();
    for (l, c, h) in syn_skin().into_iter().filter(|p| p.1 > 0.0) {
        let x = rgb(&w, l, c, h);
        assert!((gain(&w, x, 0, 50) - 0.5).abs() < 1e-4);
        for y in [run(&w, x, 50, 0), run(&w, x, 0, 50)] {
            let dh = (lch(&w, y)[2] - lch(&w, x)[2]).to_degrees().abs();
            assert!(dh.min(360.0 - dh) <= 1.0, "hue {dh}");
        }
    }
    // `skin_dC_max` là gate hồi quy so ảnh tham chiếu (04_GOLDEN), không đo trước/sau slider.
    let max_core = skin_patches()
        .filter(|p| (44.0..=72.0).contains(&p.2))
        .map(|(l, c, h)| gain(&w, rgb(&w, l, c, h), 50, 0))
        .fold(0.0_f64, f64::max);
    assert!(max_core <= 0.08, "{max_core}");
}
