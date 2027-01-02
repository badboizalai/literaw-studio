//! SPEC-R02 — dark circles on a synthetic face: two cheeks, two darker and greyer
//! under-eye bands, fine texture and one bright spot.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::float_cmp, // untouched pixels must match bit for bit
    clippy::unwrap_used
)]

use literaw_ai::parsing::smoothstep;
use literaw_color::{
    measure::{Mt0, delta_e_2000},
    oklab::OklabWork,
};
use literaw_retouch::skin::{
    dark_circle::{apply_dark_circle, cheek_references, dark_circle_delta, low_band},
    gauss::fine_gaussian,
};
use proptest::prelude::*;

const W: u32 = 400;
const H: u32 = 280;
const FACE_W: f32 = 384.0;
const CHEEK: [f32; 3] = [0.70, 0.045, 0.050];
/// The subject's left comes first and lies on the right of the image.
const EYES: [[f32; 2]; 2] = [[290.0, 80.0], [110.0, 80.0]];
const PATCHES: [[[f32; 2]; 3]; 2] = [
    [[260.0, 160.0], [330.0, 170.0], [285.0, 230.0]],
    [[140.0, 160.0], [70.0, 170.0], [115.0, 230.0]],
];

struct Scene {
    rgb: Vec<[f32; 3]>,
    lab: Vec<[f32; 3]>,
    alpha: Vec<[f32; 2]>,
    support: Vec<f32>,
}

/// 1 inside `inner` times the under-eye radii, 0 outside `outer` times.
fn ellipse([cx, cy]: [f32; 2], [x, y]: [f32; 2], inner: f32, outer: f32) -> f32 {
    1.0 - smoothstep(inner, outer, ((x - cx) / 50.0).hypot((y - cy) / 24.0))
}

fn scene(work: &OklabWork) -> Scene {
    let mut scene = Scene {
        rgb: Vec::new(),
        lab: Vec::new(),
        alpha: Vec::new(),
        support: vec![1.0; (W * H) as usize],
    };
    for i in 0..W * H {
        let p = [(i % W) as f32 + 0.5, (i / W) as f32 + 0.5];
        let circle = EYES.map(|eye| ellipse(eye, p, 0.3, 1.5));
        let dark = circle[0].max(circle[1]);
        // A soft highlight, as on a puffy lid, a little lighter than the cheek.
        let spot = ellipse(EYES[0], p, 0.0, 1.2);
        let texture = 0.012 * (p[0] * 1.9).sin() * (p[1] * 2.3).cos();
        let lab = [
            CHEEK[0] - 0.11 * dark + 0.14 * spot + texture,
            CHEEK[1] * (1.0 - 0.35 * dark),
            CHEEK[2] * (1.0 - 0.40 * dark),
        ];
        let rgb = work.to_work(lab.map(f64::from)).map(|v| v as f32);
        scene.rgb.push(rgb);
        scene.alpha.push(EYES.map(|eye| ellipse(eye, p, 0.7, 1.3)));
    }
    scene.lab = to_lab(work, &scene.rgb);
    scene
}

fn to_lab(work: &OklabWork, rgb: &[[f32; 3]]) -> Vec<[f32; 3]> {
    rgb.iter()
        .map(|p| work.from_work(p.map(f64::from)).map(|v| v as f32))
        .collect()
}

fn references(s: &Scene, support: &[f32]) -> Option<[[f32; 3]; 2]> {
    let low = low_band(&s.lab, support, W, H, FACE_W);
    cheek_references(
        &s.lab,
        &low,
        support,
        [W, H],
        PATCHES.each_ref().map(|p| &p[..]),
    )
}

fn run(work: &OklabWork, s: &Scene, amount: u8, opacity: f32) -> Vec<[f32; 3]> {
    let low = low_band(&s.lab, &s.support, W, H, FACE_W);
    let reference = references(s, &s.support).unwrap();
    let mut out = s.rgb.clone();
    apply_dark_circle(work, &mut out, &low, &s.alpha, reference, amount, opacity);
    out
}

/// Remove the skin on one half of the face.
fn clear(support: &mut [f32], patch: usize, rows: std::ops::Range<u32>) {
    let columns = if patch == 0 { W / 2..W } else { 0..W / 2 };
    for y in rows {
        support[(y * W + columns.start) as usize..(y * W + columns.end) as usize].fill(0.0);
    }
}

// TC-UNIT-SKIN-041
#[test]
fn lifts_towards_the_cheek_without_passing_it_or_touching_texture() {
    let work = OklabWork::new().unwrap();
    let s = scene(&work);
    let reference = references(&s, &s.support).unwrap();
    for cheek in reference {
        for (got, want) in cheek.into_iter().zip(CHEEK) {
            assert!((got - want).abs() < 0.003, "{reference:?}");
        }
    }
    let before = low_band(&s.lab, &s.support, W, H, FACE_W);
    let out = run(&work, &s, 100, 1.0);
    let lab = to_lab(&work, &out);
    let after = low_band(&lab, &s.support, W, H, FACE_W);

    let (mut brighter, mut excess) = (0, f32::MIN);
    for i in 0..s.lab.len() {
        if s.alpha[i] == [0.0; 2] {
            assert_eq!(out[i], s.rgb[i]);
            continue;
        }
        let l_ref = reference[usize::from(s.alpha[i][1] > 0.0)][0];
        let lift = lab[i][0] - s.lab[i][0];
        assert!((-1e-5..=0.10 + 1e-5).contains(&lift), "pixel {i}: {lift}");
        if before[i][0] >= l_ref {
            brighter += 1;
            assert!(lift.abs() < 1e-5, "pixel {i} is above the cheek: {lift}");
        } else {
            excess = excess.max(after[i][0] - l_ref);
        }
    }
    assert!(
        brighter > 100,
        "the spot must cover some pixels: {brighter}"
    );
    assert!(excess <= 0.01, "B1 passes the cheek by {excess}");

    let energy = |lab: &[[f32; 3]]| {
        let luma: Vec<_> = lab.iter().map(|p| p[0]).collect();
        let b0 = fine_gaussian(&luma, &s.support, W, H, 0.006 * FACE_W);
        (0..luma.len())
            .map(|i| f64::from((s.alpha[i][0] + s.alpha[i][1]) * (luma[i] - b0[i]).abs()))
            .sum::<f64>()
    };
    let ratio = energy(&lab) / energy(&s.lab);
    println!("TC-UNIT-SKIN-041: B1 − L_ref max {excess:.5}, P energy ratio {ratio:.5}");
    assert!((ratio - 1.0).abs() <= 0.03, "P energy ratio {ratio}");
}

// TC-UNIT-SKIN-041
#[test]
fn recovers_chroma_and_reduces_the_difference_to_the_cheek() {
    let (work, mt) = (OklabWork::new().unwrap(), Mt0::new().unwrap());
    let s = scene(&work);
    let mean = |rgb: &[[f32; 3]], keep: &dyn Fn(usize) -> bool| {
        let samples: Vec<_> = (0..rgb.len())
            .filter(|&i| keep(i))
            .map(|i| mt.lab(rgb[i], 1.0))
            .collect();
        [0, 1, 2].map(|c| samples.iter().map(|p| p[c]).sum::<f64>() / samples.len() as f64)
    };
    // The right eye has no bright spot.
    let under_eye = |i: usize| s.alpha[i][1] == 1.0;
    let cheek = mean(&s.rgb, &|i| i as u32 / W > 180);
    let gap = |rgb: &[[f32; 3]]| delta_e_2000(mean(rgb, &under_eye), cheek);
    let chroma = |lab: [f64; 3]| lab[1].hypot(lab[2]);
    let initial = gap(&s.rgb);
    for (amount, least) in [(50, 0.25), (100, 0.40)] {
        let out = run(&work, &s, amount, 1.0);
        let reduction = 1.0 - gap(&out) / initial;
        let ratio = chroma(mean(&out, &under_eye)) / chroma(cheek);
        println!("TC-UNIT-SKIN-041: amount {amount}, gap cut {reduction:.3}, C* ratio {ratio:.3}");
        assert!(reduction >= least, "amount {amount}: {reduction}");
        assert!(amount < 100 || ratio >= 0.8, "C* ratio {ratio}");
    }
}

// TC-UNIT-SKIN-041
#[test]
fn falls_back_to_the_other_cheek_then_to_no_reference() {
    let work = OklabWork::new().unwrap();
    let mut s = scene(&work);
    // Different cheeks show where each reference comes from.
    for (i, lab) in s.lab.iter_mut().enumerate() {
        if i as u32 % W < W / 2 && i as u32 / W > 140 {
            lab[0] -= 0.1;
        }
    }
    let both = references(&s, &s.support).unwrap();
    assert!((both[0][0] - both[1][0] - 0.1).abs() < 0.005, "{both:?}");

    let mut support = s.support.clone();
    clear(&mut support, 0, 140..H);
    let one = references(&s, &support).unwrap();
    assert_eq!(one[0], one[1]);
    assert!((one[0][0] - both[1][0]).abs() < 0.005);
    clear(&mut support, 1, 140..H);
    assert_eq!(references(&s, &support), None);

    // A patch needs half of its area on the skin. Cover it from the top down.
    let covered = |rows| {
        let mut support = s.support.clone();
        clear(&mut support, 0, rows);
        references(&s, &support).unwrap()[0][0]
    };
    assert!((covered(140..175) - both[0][0]).abs() < 0.005);
    assert!((covered(140..205) - both[1][0]).abs() < 0.005);
}

// TC-UNIT-SKIN-041
#[test]
fn zero_strength_is_identity_and_opacity_scales_the_change() {
    let work = OklabWork::new().unwrap();
    let s = scene(&work);
    assert_eq!(run(&work, &s, 0, 1.0), s.rgb);
    assert_eq!(run(&work, &s, 100, 0.0), s.rgb);
    let full = to_lab(&work, &run(&work, &s, 100, 1.0));
    let half = to_lab(&work, &run(&work, &s, 100, 0.5));
    for ((full, half), before) in full.iter().zip(&half).zip(&s.lab) {
        for c in 0..3 {
            assert!((half[c] - f32::midpoint(before[c], full[c])).abs() < 1e-5);
        }
    }
}

proptest! {
    // TC-UNIT-SKIN-041
    #[test]
    fn delta_is_capped_and_never_passes_the_reference(
        low in [0.0f32..1.2, -0.2f32..0.2, -0.2f32..0.2],
        reference in [0.0f32..1.2, -0.2f32..0.2, -0.2f32..0.2],
        amount in 0u8..=100,
        alpha in 0.0f32..=1.0,
    ) {
        let [dl, da, db] = dark_circle_delta(low, reference, amount, alpha);
        prop_assert!((0.0..=0.10).contains(&dl));
        if low[0] >= reference[0] {
            prop_assert_eq!(dl, 0.0);
        } else {
            prop_assert!(low[0] + dl <= reference[0]);
        }
        let share = f32::from(amount) / 100.0 * 0.6 * alpha;
        prop_assert!((da - share * (reference[1] - low[1])).abs() < 1e-6);
        prop_assert!((db - share * (reference[2] - low[2])).abs() < 1e-6);
    }
}
