// T-P03-02 — self-tests of re-mosaic and metrics (AC-P03-03, AC-P03-04).
// Exact comparisons and small-size casts are intentional here.
#![allow(
    clippy::float_cmp,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
use literaw_testkit::demosaic_metrics::{cpsnr, false_color, maze_ratio, zipper};
use literaw_testkit::mosaic_synth::{Pattern, remosaic};
use std::f64::consts::TAU;

/// xorshift, uniform in [0,1).
fn noise(n: usize) -> Vec<f32> {
    let mut s = 0x9E37_79B9_7F4A_7C15_u64;
    (0..n)
        .map(|_| {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            (s >> 40) as f32 / (1u32 << 24) as f32
        })
        .collect()
}

#[test]
fn cpsnr_of_identical_images_is_infinite() {
    let img = vec![[0.1, 0.5, 0.9]; 64];
    assert_eq!(cpsnr(&img, &img, 8, 8, 0), f64::INFINITY);
}

#[test]
fn cpsnr_of_known_error_and_border() {
    let gt = vec![[0.5; 3]; 64];
    let mut out = vec![[0.6; 3]; 64];
    assert!((cpsnr(&gt, &out, 8, 8, 0) - 20.0).abs() < 1e-4);
    // only the border differs
    out = gt.clone();
    out[0] = [1.0; 3];
    out[63] = [0.0; 3];
    assert_eq!(cpsnr(&gt, &out, 8, 8, 1), f64::INFINITY);
}

#[test]
fn false_color_of_neutral_is_zero_and_masked() {
    let mut lab = vec![[50.0, 0.0, 0.0]; 4];
    assert_eq!(false_color(&lab, &[true; 4]), 0.0);
    lab[0] = [50.0, 3.0, -4.0];
    assert_eq!(false_color(&lab, &[true, true, false, false]), 3.5);
    assert_eq!(false_color(&lab, &[false; 4]), 0.0);
}

#[test]
fn zipper_detects_alternation_only() {
    let n = 32;
    let mask = vec![true; n * n];
    let image = |f: &dyn Fn(usize, usize) -> f32| -> Vec<[f32; 3]> {
        (0..n * n).map(|i| [f(i % n, i / n), 0.5, 0.5]).collect()
    };
    let flat = image(&|_, _| 0.5);
    let step = image(&|x, _| if x < n / 2 { 0.2 } else { 0.8 });
    let along_x = image(&|x, _| if x % 2 == 0 { 0.4 } else { 0.6 });
    let along_y = image(&|_, y| if y % 2 == 0 { 0.4 } else { 0.6 });
    assert_eq!(zipper(&flat, n, n, &mask), 0.0);
    assert_eq!(zipper(&step, n, n, &mask), 0.0);
    assert!(zipper(&along_x, n, n, &mask) > 0.1);
    assert!(zipper(&along_y, n, n, &mask) > 0.1);
    assert_eq!(zipper(&along_x, n, n, &vec![false; n * n]), 0.0);
}

#[test]
fn maze_ratio_of_white_noise_is_about_one() {
    let r = maze_ratio(&noise(256 * 256), 256, 256);
    assert!((0.8..=1.2).contains(&r), "{r}");
}

#[test]
fn maze_ratio_flags_periodic_pattern() {
    for f in [1.0 / 6.0, 1.0 / 3.0] {
        let g: Vec<f32> = noise(256 * 256)
            .iter()
            .enumerate()
            .map(|(i, v)| v * 0.1 + 0.1 * (TAU * f * (i % 256) as f64).cos() as f32)
            .collect();
        let r = maze_ratio(&g, 256, 256);
        assert!(r > 2.0, "f={f}: {r}");
    }
    assert_eq!(maze_ratio(&vec![0.3; 64 * 64], 64, 64), 0.0);
}

#[test]
fn bayer_phases() {
    let tile = |p: Pattern| [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(x, y)| p.color_at(x, y));
    assert_eq!(tile(Pattern::Rggb), [0, 1, 1, 2]);
    assert_eq!(tile(Pattern::Bggr), [2, 1, 1, 0]);
    assert_eq!(tile(Pattern::Grbg), [1, 0, 2, 1]);
    assert_eq!(tile(Pattern::Gbrg), [1, 2, 0, 1]);
}

#[test]
fn xtrans_blocks_have_5g_2r_2b() {
    for p in [Pattern::XTrans0, Pattern::XTrans3] {
        for (ox, oy) in [(0, 0), (3, 0), (0, 3), (3, 3), (6, 6)] {
            let mut count = [0; 3];
            for i in 0..9 {
                count[p.color_at(ox + i % 3, oy + i / 3)] += 1;
            }
            assert_eq!(count, [2, 5, 2]);
        }
    }
    let row = |p: Pattern| [0, 1, 2, 3, 4, 5].map(|x| p.color_at(x, 0));
    assert_ne!(row(Pattern::XTrans0), row(Pattern::XTrans3));
}

#[test]
fn remosaic_keeps_the_cfa_channel() {
    let (w, h) = (12, 7);
    let rgb = vec![[0.1, 0.2, 0.3]; w * h];
    for p in Pattern::ALL {
        let m = remosaic(&rgb, w, h, p);
        assert_eq!(m.len(), w * h);
        for (i, v) in m.iter().enumerate() {
            assert_eq!(*v, rgb[i][p.color_at(i % w, i / w)]);
        }
    }
}
