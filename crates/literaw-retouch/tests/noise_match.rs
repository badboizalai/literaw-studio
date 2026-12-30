//! REQ-M06-08, AC-M06-07 — noise matching after classic Remove.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::many_single_char_names
)]

use literaw_color::measure::delta_e_2000;
use literaw_retouch::heal::{
    CancelToken, ClassicInpaintParams, HealError, RoiAlpha, RoiImage,
    inpaint_classic::remove_classic, noise_match::match_noise,
};

const OP_ID: &str = "01JGB2Q9Z6M8T4V7X1C3E5H9KN";
const SIDE: u32 = 192;
const HOLE: std::ops::Range<u32> = 64..128;

struct Running;

impl CancelToken for Running {
    fn is_cancelled(&self) -> bool {
        false
    }
}

/// Standard normal sample of one channel of one pixel.
fn gauss(i: u32, c: u32) -> f32 {
    let uniform = |salt: u32| {
        let mut n = i.wrapping_mul(0x9e37_79b1) ^ (c * 2 + salt).wrapping_mul(0x85eb_ca77);
        n = (n ^ (n >> 15)).wrapping_mul(0x2c1b_3c6d);
        n = (n ^ (n >> 12)).wrapping_mul(0x297a_2d39);
        (f32::from(((n ^ (n >> 15)) >> 16) as u16) + 0.5) / 65_536.0
    };
    (-2.0 * uniform(0).ln()).sqrt() * (std::f32::consts::TAU * uniform(1)).cos()
}

fn image(value: impl Fn(u32, u32, u32) -> f32) -> RoiImage {
    let mut px = Vec::new();
    for y in 0..SIDE {
        for x in 0..SIDE {
            px.extend((0..3).map(|c| value(x, y, c)));
        }
    }
    RoiImage {
        w: SIDE,
        h: SIDE,
        px,
    }
}

fn hole() -> RoiAlpha {
    let a = (0..SIDE * SIDE)
        .map(|i| {
            let inside = HOLE.contains(&(i % SIDE)) && HOLE.contains(&(i / SIDE));
            if inside { 1.0 } else { 0.0 }
        })
        .collect();
    RoiAlpha {
        w: SIDE,
        h: SIDE,
        a,
    }
}

fn at(img: &RoiImage, x: u32, y: u32, c: u32) -> f64 {
    f64::from(img.px[((y * img.w + x) * 3 + c) as usize])
}

/// Noise σ from the RMS of the 4-neighbour Laplacian, whose white-noise gain is √20.
fn sigma(img: &RoiImage, xs: std::ops::Range<u32>, ys: std::ops::Range<u32>, c: u32) -> f64 {
    let (mut sum, mut n) = (0.0, 0.0);
    for y in ys {
        for x in xs.clone() {
            let h = 4.0 * at(img, x, y, c)
                - at(img, x - 1, y, c)
                - at(img, x + 1, y, c)
                - at(img, x, y - 1, c)
                - at(img, x, y + 1, c);
            sum += h * h;
            n += 1.0;
        }
    }
    (sum / n / 20.0).sqrt()
}

/// CIELAB (D65) of a linear sRGB colour.
fn lab([r, g, b]: [f64; 3]) -> [f64; 3] {
    let f = |t: f64| {
        if t > 216.0 / 24_389.0 {
            t.cbrt()
        } else {
            (24_389.0 / 27.0 * t + 16.0) / 116.0
        }
    };
    let x = f((0.412_456 * r + 0.357_576 * g + 0.180_438 * b) / 0.950_47);
    let y = f(0.212_673 * r + 0.715_152 * g + 0.072_175 * b);
    let z = f((0.019_334 * r + 0.119_192 * g + 0.950_304 * b) / 1.088_83);
    [116.0 * y - 16.0, 500.0 * (x - y), 200.0 * (y - z)]
}

// TC-GOLD-HEAL-003
#[test]
fn filled_noise_matches_the_ring_and_the_seam_stays_invisible() {
    const SIGMA: [f32; 3] = [0.012, 0.010, 0.014];
    const BASE: [f32; 3] = [0.30, 0.22, 0.16];
    let clean = image(|x, y, c| BASE[c as usize] + 0.000_4 * (x + y / 2) as f32);
    let noisy =
        image(|x, y, c| at(&clean, x, y, c) as f32 + SIGMA[c as usize] * gauss(y * SIDE + x, c));
    let alpha = hole();
    let mut input = noisy.clone();
    for y in HOLE {
        for x in HOLE {
            let i = ((y * SIDE + x) * 3) as usize;
            input.px[i..i + 3].copy_from_slice(&[0.9, 0.05, 0.8]);
        }
    }
    let (filled, _) = remove_classic(
        &input,
        &alpha,
        None,
        OP_ID,
        &ClassicInpaintParams::default(),
        &Running,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let out = match_noise(&filled, &alpha, OP_ID).unwrap_or_else(|e| panic!("{e}"));

    for c in 0..3 {
        let ring = sigma(&noisy, HOLE.start - 8..HOLE.start, HOLE, c);
        let before = sigma(&filled, HOLE.start + 1..HOLE.end - 1, 65..127, c);
        let after = sigma(&out, HOLE.start + 1..HOLE.end - 1, 65..127, c);
        println!("channel {c}: ring {ring:.5} fill {before:.5} matched {after:.5}");
        assert!(
            (after / ring - 1.0).abs() <= 0.2,
            "channel {c}: {after} / {ring}"
        );
    }

    // Seam: the outer 4 px of the hole against the noise-free truth, on 5×5 means: grain is
    // random, so two noisy realisations differ by it even when the tone is exact.
    let mean = |img: &RoiImage, x: u32, y: u32| {
        lab(std::array::from_fn(|c| {
            (y - 2..=y + 2)
                .flat_map(|v| (x - 2..=x + 2).map(move |u| (u, v)))
                .map(|(u, v)| at(img, u, v, c as u32))
                .sum::<f64>()
                / 25.0
        }))
    };
    let mut seam: Vec<f64> = HOLE
        .flat_map(|y| HOLE.map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let inner = HOLE.start + 4..HOLE.end - 4;
            !(inner.contains(&x) && inner.contains(&y))
        })
        .map(|(x, y)| delta_e_2000(mean(&out, x, y), mean(&clean, x, y)))
        .collect();
    seam.sort_by(f64::total_cmp);
    let p95 = seam[seam.len() * 95 / 100];
    println!("seam ΔE00 p95 {p95:.3}");
    assert!(p95 <= 1.5, "seam ΔE00 p95 {p95}");
}

// TC-GOLD-HEAL-003
#[test]
fn noise_is_seeded_by_the_op_and_stays_inside_the_hole() {
    let img = image(|x, y, c| {
        let inside = HOLE.contains(&x) && HOLE.contains(&y);
        0.25 + if inside {
            0.0
        } else {
            0.01 * gauss(y * SIDE + x, c)
        }
    });
    let alpha = hole();
    let run = |id| match_noise(&img, &alpha, id).unwrap_or_else(|e| panic!("{e}"));
    let out = run(OP_ID);
    assert_eq!(out, run(OP_ID), "same op id, same bits");
    assert_ne!(out, run("01JGB2Q9Z6M8T4V7X1C3E5H9KP"));
    for (i, a) in alpha.a.iter().enumerate() {
        if *a == 0.0 {
            assert_eq!(out.px[3 * i..3 * i + 3], img.px[3 * i..3 * i + 3]);
        }
    }
}

// TC-GOLD-HEAL-003
#[test]
fn noise_variance_follows_the_local_signal() {
    let img = image(|x, y, c| {
        if HOLE.contains(&x) && HOLE.contains(&y) {
            if x < SIDE / 2 { 0.1 } else { 0.4 }
        } else {
            0.25 + 0.01 * gauss(y * SIDE + x, c)
        }
    });
    let out = match_noise(&img, &hole(), OP_ID).unwrap_or_else(|e| panic!("{e}"));
    for c in 0..3 {
        // Away from the step, where the Laplacian sees noise only.
        let dark = sigma(&out, 66..94, 66..126, c);
        let bright = sigma(&out, 98..126, 66..126, c);
        // Variance ∝ mean: 4× the signal is 2× the σ.
        assert!((bright / dark - 2.0).abs() < 0.25, "{bright} / {dark}");
    }
}

// TC-GOLD-HEAL-003
#[test]
fn a_fill_that_is_already_as_noisy_is_left_alone() {
    let img = image(|x, y, c| 0.25 + 0.01 * gauss(y * SIDE + x, c));
    let alpha = hole();
    let out = match_noise(&img, &alpha, OP_ID).unwrap_or_else(|e| panic!("{e}"));
    for c in 0..3 {
        let before = sigma(&img, 65..127, 65..127, c);
        let after = sigma(&out, 65..127, 65..127, c);
        assert!((after / before - 1.0).abs() < 0.1, "{after} / {before}");
    }
}

// TC-GOLD-HEAL-003
#[test]
fn mismatched_buffers_are_rejected() {
    let img = image(|_, _, _| 0.25);
    let alpha = RoiAlpha {
        w: 1,
        h: 1,
        a: vec![1.0],
    };
    assert!(matches!(
        match_noise(&img, &alpha, OP_ID),
        Err(HealError::InvalidArg { .. })
    ));
}
