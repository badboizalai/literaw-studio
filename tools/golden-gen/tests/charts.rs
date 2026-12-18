// T-P03-02 — chart self-tests (inputs of TC-GOLD-DEMOS-003, AC-P03-04).
// Exact comparisons and small-size casts are intentional here.
#![allow(
    clippy::float_cmp,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
use golden_gen::charts::{add_noise, flat_gray, siemens_star, slanted_edge, zone_plate};

fn assert_gray_unit(img: &[[f32; 3]], n: usize) {
    assert_eq!(img.len(), n * n);
    for p in img {
        assert!(p[0] == p[1] && p[1] == p[2], "not neutral: {p:?}");
        assert!((0.0..=1.0).contains(&p[0]));
    }
}

#[test]
fn charts_are_neutral_and_in_range() {
    assert_gray_unit(&siemens_star(64, 36), 64);
    assert_gray_unit(&zone_plate(64), 64);
    assert_gray_unit(&slanted_edge(64, 5.0), 64);
    assert_gray_unit(&flat_gray(64, 0.18), 64);
}

#[test]
fn slanted_edge_is_tilted() {
    let n = 128;
    let img = slanted_edge(n, 5.0);
    let dark = |row: usize| {
        img[row * n..(row + 1) * n]
            .iter()
            .filter(|p| p[0] < 0.5)
            .count()
    };
    // tan(5°) · 100 rows ≈ 8.7 px
    let shift = dark(114).abs_diff(dark(14));
    assert!((8..=10).contains(&shift), "{shift}");
}

#[test]
fn siemens_star_alternates_along_a_circle() {
    let (n, spokes) = (256usize, 36u32);
    let img = siemens_star(n, spokes);
    let at = |k: u32| {
        let a = f64::from(k) / 3600.0 * std::f64::consts::TAU;
        let c = n as f64 / 2.0;
        img[(c + 100.0 * a.sin()) as usize * n + (c + 100.0 * a.cos()) as usize][0] > 0.5
    };
    let flips = (0..3600).filter(|&k| at(k) != at((k + 1) % 3600)).count();
    assert_eq!(flips, 2 * spokes as usize);
}

#[test]
fn noise_is_seeded_and_grows_with_iso() {
    let std_dev = |iso| {
        let mut img = flat_gray(128, 0.18);
        add_noise(&mut img, iso, 7);
        let v: Vec<f64> = img.iter().flatten().map(|&x| f64::from(x)).collect();
        let mean = v.iter().sum::<f64>() / v.len() as f64;
        assert!((mean - 0.18).abs() < 0.002, "biased: {mean}");
        (v.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / v.len() as f64).sqrt()
    };
    let (lo, mid, hi) = (std_dev(100), std_dev(3200), std_dev(12800));
    assert!(lo < mid && mid < hi, "{lo} {mid} {hi}");

    let run = |seed| {
        let mut img = flat_gray(16, 0.18);
        add_noise(&mut img, 3200, seed);
        img
    };
    assert_eq!(run(1), run(1));
    assert_ne!(run(1), run(2));
}
