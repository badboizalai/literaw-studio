//! REQ-M06-06, REQ-M06-14 — classic exemplar Remove.

use std::sync::atomic::{AtomicU32, Ordering};

use literaw_retouch::heal::{
    CancelToken, ClassicInpaintParams, HealError, RoiAlpha, RoiImage,
    inpaint_classic::{ClassicStats, remove_classic},
};

const OP_ID: &str = "01JGB2Q9Z6M8T4V7X1C3E5H9KN";

struct Running;

impl CancelToken for Running {
    fn is_cancelled(&self) -> bool {
        false
    }
}

/// Uniform `[0, 1)` value of a lattice point.
fn hash(x: i32, y: i32, salt: u32) -> f32 {
    let mut n = x
        .cast_unsigned()
        .wrapping_mul(0x9e37_79b1)
        .wrapping_add(y.cast_unsigned().wrapping_mul(0x85eb_ca77))
        .wrapping_add(salt.wrapping_mul(0xc2b2_ae3d));
    n = (n ^ (n >> 15)).wrapping_mul(0x2c1b_3c6d);
    n = (n ^ (n >> 12)).wrapping_mul(0x297a_2d39);
    f32::from(((n ^ (n >> 15)) >> 16) as u16) / 65_536.0
}

/// Smooth value noise in `[-0.5, 0.5)`; `period` lattice cells repeat when it is positive.
fn value_noise(x: f32, y: f32, period: i32, salt: u32) -> f32 {
    let (fx, fy) = (x.floor(), y.floor());
    #[allow(clippy::cast_possible_truncation)]
    let (ix, iy) = (fx as i32, fy as i32);
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    let (tx, ty) = (ease(x - fx), ease(y - fy));
    let at = |dx: i32, dy: i32| {
        let wrap = |v: i32| if period > 0 { v.rem_euclid(period) } else { v };
        hash(wrap(ix + dx), wrap(iy + dy), salt)
    };
    let top = at(0, 0) + tx * (at(1, 0) - at(0, 0));
    let bottom = at(0, 1) + tx * (at(1, 1) - at(0, 1));
    top + ty * (bottom - top) - 0.5
}

/// Display-referred colour of one texture pixel. Brick, grass and water repeat (AC-M06-06
/// asks for repeating texture); sand and wall do not.
fn texel(name: &str, x: u16, y: u16) -> [f32; 3] {
    let (ix, iy) = (i32::from(x), i32::from(y));
    let (fx, fy) = (f32::from(x), f32::from(y));
    let grain = |amount: f32| (hash(ix, iy, 1) - 0.5) * amount;
    match name {
        "brick" => {
            let row = iy / 30;
            let sx = ix + 32 * (row % 2);
            if iy % 30 < 4 || sx % 64 < 4 {
                [0.62 + grain(0.04); 3]
            } else {
                let tone = (hash(sx / 64, row, 2) - 0.5) * 0.06 + grain(0.05);
                [0.55 + tone, 0.30 + tone, 0.24 + tone]
            }
        }
        "grass" => {
            // Slanted blades from stretched noise that repeats every 96 px.
            let slant = fx + 0.5 * fy;
            let blades = value_noise(slant / 6.0, fy / 24.0, 16, 3);
            let clumps = value_noise(slant / 12.0, fy / 12.0, 8, 4);
            let v = 0.30 * blades + 0.12 * clumps + grain(0.04);
            [0.28 + 0.8 * v, 0.44 + v, 0.18 + 0.5 * v]
        }
        "sand" => {
            let v = grain(0.10) + 0.05 * value_noise(fx / 3.0, fy / 3.0, 0, 5);
            [0.74 + v, 0.65 + v, 0.50 + 0.9 * v]
        }
        "water" => {
            let v = 0.06 * (fx * 0.11 + 0.9 * (fy * 0.05).sin()).sin()
                + 0.05 * (fy * 0.23 + fx * 0.04).sin()
                + grain(0.02);
            [0.22 + 0.6 * v, 0.42 + v, 0.55 + v]
        }
        _ => {
            let v = 0.05 * value_noise(fx / 90.0, fy / 90.0, 0, 6)
                + 0.04 * value_noise(fx / 7.0, fy / 7.0, 0, 7)
                + grain(0.03);
            [0.80 + v, 0.78 + v, 0.72 + v]
        }
    }
}

fn decode(v: f32) -> f32 {
    v.max(0.0).powf(2.2)
}

fn encode(v: f32) -> f32 {
    v.max(0.0).powf(1.0 / 2.2)
}

/// A clean texture, the same image with a magenta square over it, and the square's mask.
fn scene(name: &str, side: u16, hole: u16) -> (RoiImage, RoiImage, RoiAlpha) {
    let (x0, y0) = ((side - hole) / 2 + 5, (side - hole) / 2 - 3);
    let mut clean = RoiImage {
        w: u32::from(side),
        h: u32::from(side),
        px: Vec::new(),
    };
    let mut alpha = RoiAlpha {
        w: clean.w,
        h: clean.h,
        a: Vec::new(),
    };
    let mut input = clean.clone();
    for y in 0..side {
        for x in 0..side {
            let inside = (x0..x0 + hole).contains(&x) && (y0..y0 + hole).contains(&y);
            let rgb = texel(name, x, y).map(decode);
            clean.px.extend(rgb);
            input.px.extend(if inside { [0.9, 0.05, 0.8] } else { rgb });
            alpha.a.push(if inside { 1.0 } else { 0.0 });
        }
    }
    (clean, input, alpha)
}

fn remove(input: &RoiImage, alpha: &RoiAlpha) -> (RoiImage, ClassicStats) {
    remove_classic(
        input,
        alpha,
        None,
        OP_ID,
        &ClassicInpaintParams::default(),
        &Running,
    )
    .unwrap_or_else(|e| panic!("{e}"))
}

/// PSNR inside the hole on display-encoded RGB with peak 1.
fn psnr(a: &RoiImage, b: &RoiImage, hole: &RoiAlpha) -> f64 {
    let (mut sum, mut n) = (0.0, 0.0);
    for (i, _) in hole.a.iter().enumerate().filter(|(_, a)| **a > 0.0) {
        for c in 0..3 {
            sum += f64::from(encode(a.px[3 * i + c]) - encode(b.px[3 * i + c])).powi(2);
            n += 1.0;
        }
    }
    -10.0 * (sum / n).log10()
}

/// The hole filled with the mean of the known pixels: what a blind blur would score.
fn flat_fill(input: &RoiImage, hole: &RoiAlpha) -> RoiImage {
    let known = || input.px.chunks_exact(3).zip(&hole.a);
    let mut mean = [0.0f32; 3];
    let mut n = 0.0f32;
    for (px, _) in known().filter(|(_, a)| **a <= 0.0) {
        n += 1.0;
        for c in 0..3 {
            mean[c] += (px[c] - mean[c]) / n;
        }
    }
    let px = known()
        .flat_map(
            |(px, &a)| {
                if a > 0.0 { mean } else { [px[0], px[1], px[2]] }
            },
        )
        .collect();
    RoiImage { px, ..*input }
}

// TC-UNIT-HEAL-006
#[test]
fn remove_is_bit_identical_on_one_and_eight_threads() {
    let (_, input, alpha) = scene("brick", 1_000, 200);
    let run = |threads| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap()
            .install(|| remove(&input, &alpha))
    };
    let (one, stats) = run(1);
    let (eight, eight_stats) = run(8);
    let bits = |img: &RoiImage| img.px.iter().map(|v| v.to_bits()).collect::<Vec<_>>();
    assert!(bits(&one) == bits(&eight), "1 and 8 threads differ");
    assert_eq!(stats, eight_stats);
    // The coarsest hole must have an inscribed radius of at most 3 px.
    assert_eq!(stats.levels, 6);
}

// TC-GOLD-HEAL-001
#[test]
fn remove_restores_the_texture_set_without_visible_repeats() {
    for (name, repeats) in [
        ("brick", true),
        ("grass", true),
        ("sand", false),
        ("water", true),
        ("wall", false),
    ] {
        let (clean, input, alpha) = scene(name, 1_000, 200);
        let (out, stats) = remove(&input, &alpha);
        let score = psnr(&out, &clean, &alpha);
        let flat = psnr(&flat_fill(&input, &alpha), &clean, &alpha);
        println!(
            "{name}: PSNR {score:.2} dB (flat fill {flat:.2} dB), reused > 20: {:.3} %",
            100.0 * stats.reused_over_20
        );
        assert!(score >= 24.0, "{name}: {score:.2} dB");
        assert!(stats.reused_over_20 <= 0.05, "{name}: {stats:?}");
        assert!(
            !repeats || score >= flat + 3.0,
            "{name}: no better than flat"
        );
        for ((a, b), _) in out
            .px
            .chunks_exact(3)
            .zip(input.px.chunks_exact(3))
            .zip(&alpha.a)
            .filter(|(_, a)| **a <= 0.0)
        {
            assert_eq!(a, b, "{name}: a pixel outside the hole changed");
        }
    }
}

// TC-GOLD-HEAL-001
#[test]
fn reuse_is_reported_when_sources_are_scarce() {
    // A free 9 × 9 px corner holds four source patches for several hundred filled ones.
    let (_, input, alpha) = scene("sand", 60, 20);
    let mut forbidden = alpha.clone();
    for (i, a) in forbidden.a.iter_mut().enumerate() {
        *a = f32::from(u8::from(i % 60 >= 9 || i / 60 >= 9));
    }
    let (_, stats) = remove_classic(
        &input,
        &alpha,
        Some(&forbidden),
        OP_ID,
        &ClassicInpaintParams::default(),
        &Running,
    )
    .unwrap();
    assert!(stats.reused_over_20 > 0.9, "{stats:?}");
}

// TC-UNIT-HEAL-006
#[test]
fn remove_never_copies_forbidden_or_distant_pixels() {
    // Left of the hole is green and forbidden, the far right is green and out of reach.
    let (w, h) = (400u16, 60u16);
    let mut input = RoiImage {
        w: u32::from(w),
        h: u32::from(h),
        px: Vec::new(),
    };
    let mut hole = RoiAlpha {
        w: input.w,
        h: input.h,
        a: Vec::new(),
    };
    let mut forbidden = hole.clone();
    for y in 0..h {
        for x in 0..w {
            let green = !(100..120 + 64).contains(&x);
            let grey = 0.3 + 0.1 * hash(i32::from(x), i32::from(y), 8);
            input
                .px
                .extend(if green { [0.0, 0.9, 0.0] } else { [grey; 3] });
            // The hole touches the top edge.
            hole.a
                .push(f32::from(u8::from((100..120).contains(&x) && y < 20)));
            forbidden.a.push(f32::from(u8::from(x < 100)));
        }
    }
    let (out, _) = remove_classic(
        &input,
        &hole,
        Some(&forbidden),
        OP_ID,
        &ClassicInpaintParams::default(),
        &Running,
    )
    .unwrap();
    for (px, _) in out
        .px
        .chunks_exact(3)
        .zip(&hole.a)
        .filter(|(_, a)| **a > 0.0)
    {
        assert!((px[0] - px[1]).abs() < 1e-6, "green was copied: {px:?}");
        assert!((0.3 - 1e-6..=0.4 + 1e-6).contains(&px[0]), "{px:?}");
    }
}

// TC-UNIT-HEAL-006
#[test]
fn remove_blends_by_the_hole_alpha() {
    let (_, input, full) = scene("sand", 200, 30);
    let mut half = full.clone();
    for a in &mut half.a {
        *a *= 0.5;
    }
    let (filled, _) = remove(&input, &full);
    let (blended, _) = remove(&input, &half);
    for i in 0..input.px.len() {
        let expected = f32::midpoint(input.px[i], filled.px[i]);
        assert!((blended.px[i] - expected).abs() <= 1e-6);
    }
    let empty = RoiAlpha {
        a: vec![0.0; full.a.len()],
        ..full
    };
    assert_eq!(remove(&input, &empty).0, input);
}

// TC-UNIT-HEAL-006
#[test]
fn remove_stops_on_cancel_and_rejects_bad_input() {
    struct After(AtomicU32);

    impl CancelToken for After {
        fn is_cancelled(&self) -> bool {
            self.0.fetch_add(1, Ordering::Relaxed) >= 20
        }
    }

    let (_, input, alpha) = scene("sand", 200, 30);
    let params = ClassicInpaintParams::default();
    assert_eq!(
        remove_classic(
            &input,
            &alpha,
            None,
            OP_ID,
            &params,
            &After(AtomicU32::new(0))
        ),
        Err(HealError::Cancelled)
    );

    let reason = |img: &RoiImage, hole: &RoiAlpha, forbidden: Option<&RoiAlpha>, params| {
        match remove_classic(img, hole, forbidden, OP_ID, params, &Running) {
            Err(HealError::InvalidArg { reason, .. }) => reason,
            other => panic!("expected InvalidArg, got {other:?}"),
        }
    };
    let everywhere = RoiAlpha {
        a: vec![1.0; alpha.a.len()],
        ..alpha
    };
    assert_eq!(reason(&input, &everywhere, None, &params), "no_source");
    assert_eq!(
        reason(&input, &alpha, Some(&everywhere), &params),
        "no_source"
    );
    let short = RoiAlpha {
        a: vec![1.0; 3],
        ..alpha
    };
    assert_eq!(reason(&input, &short, None, &params), "invalid_roi_alpha");
    let mut broken = input.clone();
    broken.px[0] = f32::NAN;
    assert_eq!(reason(&broken, &alpha, None, &params), "invalid_roi");
    let other_patch = ClassicInpaintParams { patch: 9, ..params };
    assert_eq!(reason(&input, &alpha, None, &other_patch), "invalid_params");
}
