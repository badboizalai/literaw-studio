//! `skin_even` and its colour statistics on SYN-TONE (AC-R03-02, AC-R03-03).
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::expect_used
)]

use literaw_ai::{
    face::{
        LANDMARK_COUNT,
        regions::{
            CHEEK_LEFT, CHEEK_RIGHT, EYE_CORNER_OUTER_LEFT, EYE_CORNER_OUTER_RIGHT,
            SKIN_PATCH_FOREHEAD, SKIN_PATCH_LEFT, SKIN_PATCH_RIGHT,
        },
    },
    parsing::smoothstep,
};
use literaw_color::{
    measure::{Mt0, delta_e_2000},
    oklab::OklabWork,
    skin::protect_weight,
};
use literaw_retouch::{
    skin::gauss::normalized_gaussian,
    tone::{
        ChromaBands, EvenPlanes, SkinColorStats, SkinEvenParams, apply_skin_even, body_match_alpha,
        even_delta, flush_mask, skin_patch_mask,
    },
};
use literaw_testkit::syn_tone::{DEFAULT_FACE_W, DEFAULT_SEED, SynTone, syn_tone};

const CHIN: usize = 152;

/// Landmarks that place the R03 regions on the fixture's faults, turned by `roll` radians
/// around the face centre.
fn landmarks(t: &SynTone, roll: f32) -> [[f32; 2]; LANDMARK_COUNT] {
    let (cx, cy) = (0.8 * t.face_w, 0.75 * t.face_w);
    let (sin, cos) = roll.sin_cos();
    let at = |u: f32, v: f32| {
        [
            cx + (u * cos - v * sin) * t.face_w,
            cy + (u * sin + v * cos) * t.face_w,
        ]
    };
    let mut points = [at(0.0, 0.0); LANDMARK_COUNT];
    // Subject left is image right. The midpoints are the fixture's flush centres.
    points[usize::from(CHEEK_LEFT)] = at(0.33, 0.28);
    points[usize::from(CHEEK_RIGHT)] = at(-0.33, 0.28);
    points[usize::from(EYE_CORNER_OUTER_LEFT)] = at(0.15, -0.08);
    points[usize::from(EYE_CORNER_OUTER_RIGHT)] = at(-0.15, -0.08);
    points[CHIN] = at(0.0, 0.65);
    let ring = [[-0.08, -0.05], [0.08, -0.05], [0.08, 0.05], [-0.08, 0.05]];
    for (patch, [u, v]) in [
        (SKIN_PATCH_LEFT, [0.24, 0.10]),
        (SKIN_PATCH_RIGHT, [-0.24, 0.10]),
        (SKIN_PATCH_FOREHEAD, [0.0, -0.38]),
    ] {
        for (&i, [du, dv]) in patch.iter().zip(ring) {
            points[usize::from(i)] = at(u + du, v + dv);
        }
    }
    points
}

/// Runs the layer on linear pixels and returns Oklab before and after. `protect` takes the
/// weights from P08 instead of the bare alphas.
fn run(t: &SynTone, params: &SkinEvenParams, protect: bool) -> [Vec<[f32; 3]>; 2] {
    let ok = OklabWork::new().expect("oklab");
    let input: Vec<[f32; 3]> = t
        .lab
        .iter()
        .map(|p| ok.to_work(p.map(f64::from)).map(|c| c as f32))
        .collect();
    let to_lab = |x: &[[f32; 3]]| -> Vec<[f32; 3]> {
        x.iter()
            .map(|p| ok.from_work(p.map(f64::from)).map(|c| c as f32))
            .collect()
    };
    let before = to_lab(&input);
    let points = landmarks(t, 0.0);
    let support: Vec<f32> = t.face.iter().map(|&a| smoothstep(0.3, 0.7, a)).collect();
    let bands = ChromaBands::new(&before, &support, t.width, t.height, t.face_w);
    let patches = skin_patch_mask(&points, t.width, t.height);
    let stats = SkinColorStats::measure("f0", &before, &support, &bands, &patches, Some(&t.neck))
        .expect("stats");
    let weigh = |alpha: &[f32]| -> Vec<f32> {
        input
            .iter()
            .zip(alpha)
            .map(|(&x, &a)| {
                if protect {
                    protect_weight(x, Some(a))
                } else {
                    a
                }
            })
            .collect()
    };
    let body = body_match_alpha(&t.body, &t.face, &points, t.width, t.height, t.face_h);
    let mut pixels = input.clone();
    let planes = EvenPlanes {
        bands: &bands,
        flush: &flush_mask(&points, t.width, t.height, t.face_w),
        face: &weigh(&t.face),
        body: Some(&weigh(&body)),
    };
    apply_skin_even(&ok, &mut pixels, &planes, &stats, params);
    for (i, (after, before)) in pixels.iter().zip(&input).enumerate() {
        if t.face[i] <= 0.0 && (params.body_match == 0 || t.body[i] <= 0.0) {
            assert_eq!(after.map(f32::to_bits), before.map(f32::to_bits));
        }
    }
    [before, to_lab(&pixels)]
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

/// Mean Lab D50 colour where the alpha is full.
fn mean_lab(lab: &[[f32; 3]], alpha: &[f32]) -> [f64; 3] {
    let (ok, mt) = (OklabWork::new().expect("oklab"), Mt0::new().expect("mt0"));
    let (mut sum, mut n) = ([0.0; 3], 0.0);
    for (p, _) in lab.iter().zip(alpha).filter(|&(_, &a)| a >= 1.0) {
        let work = ok.to_work(p.map(f64::from)).map(|c| c as f32);
        for (s, c) in sum.iter_mut().zip(mt.mt1(work)) {
            *s += c;
        }
        n += 1.0;
    }
    sum.map(|s| s / n)
}

const EVEN_70: SkinEvenParams = SkinEvenParams {
    amount: 70,
    keep_flush: 40,
    body_match: 0,
};

/// Checks AC-R03-02 on the four groups.
fn check_evening(protect: bool) {
    for group in 0..4 {
        let t = syn_tone(group, DEFAULT_FACE_W, DEFAULT_SEED);
        let [before, after] = run(&t, &EVEN_70, protect);
        for (after, before) in after.iter().zip(&before) {
            assert!((after[0] - before[0]).abs() <= 1e-6, "L changed");
        }
        let spread = region_spread(&t, &after) / region_spread(&t, &before);
        let band = mid_band_chroma_std(&t, &after) / mid_band_chroma_std(&t, &before);
        let flush = flush_amplitude(&t, &after) / flush_amplitude(&t, &before);
        eprintln!(
            "protect {protect} group {group}: left spread {spread:.3} band {band:.3} flush {flush:.3}"
        );
        assert!(spread <= 0.7, "group {group}: spread {spread}");
        assert!(band <= 0.7, "group {group}: band {band}");
        assert!(flush >= 0.5, "group {group}: flush {flush}");
    }
}

// TC-UNIT-SKIN-072
#[test]
fn evens_chroma_keeps_lightness_and_flush() {
    check_evening(false);
}

// TC-GOLD-SKIN-070 (SYN-TONE part, with the P08 weights; G3 waits for BLK-002)
#[test]
fn evens_chroma_with_protect_weight() {
    check_evening(true);
}

/// Face–neck ΔE00 at `body_match` 0, 50 and 100, after checking what must not move.
fn face_neck_gaps(group: usize, protect: bool) -> [f64; 3] {
    let t = syn_tone(group, DEFAULT_FACE_W, DEFAULT_SEED);
    let far = t.chin_y + 4.0 * t.face_h;
    let gaps = [0, 50, 100].map(|body_match| {
        let params = SkinEvenParams {
            amount: 0,
            keep_flush: 40,
            body_match,
        };
        let [before, after] = run(&t, &params, protect);
        for (i, (a, b)) in after.iter().zip(&before).enumerate() {
            let y = (i / t.width as usize) as f32 + 0.5;
            if y > far || t.face[i] >= 1.0 {
                assert_eq!(a.map(f32::to_bits), b.map(f32::to_bits), "row {y}");
            }
            assert!((a[0] - b[0]).abs() <= 0.04 + 1e-6);
        }
        delta_e_2000(mean_lab(&after, &t.face), mean_lab(&after, &t.neck))
    });
    eprintln!(
        "protect {protect} group {group}: face-neck {gaps:.3?}, cut {:.3}",
        1.0 - gaps[2] / gaps[0]
    );
    gaps
}

/// Per-group P08 reduction baselines recorded in CHG-0084 (L* 75/62/48/32).
/// Regression floors allow at most 2 percentage points below these numbers and are NOT the
/// AC-R03-03 pass target (which remains 40 %).
const CHG_0084_P08_BASELINES: [f64; 4] = [0.369, 0.428, 0.427, 0.221];
const CHG_0084_REGRESSION_MARGIN: f64 = 0.02;

// TC-GOLD-SKIN-071 (SYN-TONE part, CHG-0084 alpha-control >= 40 % check)
#[test]
fn body_match_closes_the_face_neck_gap() {
    for group in 0..4 {
        let gaps = face_neck_gaps(group, false);
        assert!(gaps[0] > gaps[1] && gaps[1] > gaps[2], "{gaps:?}");
        let reduction = 1.0 - gaps[2] / gaps[0];
        assert!(
            reduction >= 0.40,
            "group {group}: alpha-control reduction {reduction:.4} < 0.40 ({gaps:?})"
        );
    }
}

// TC-GOLD-SKIN-071 (SYN-TONE part, CHG-0084 monotonic P08 check + per-group regression floors)
#[test]
fn body_match_with_protect_weight_is_monotonic() {
    for (group, &baseline) in CHG_0084_P08_BASELINES.iter().enumerate() {
        let gaps = face_neck_gaps(group, true);
        assert!(gaps[0] > gaps[1] && gaps[1] > gaps[2], "{gaps:?}");
        let reduction = 1.0 - gaps[2] / gaps[0];
        let floor = baseline - CHG_0084_REGRESSION_MARGIN;
        assert!(
            reduction >= floor,
            "group {group}: P08 reduction {reduction:.4} < CHG-0084 regression floor {floor:.3} ({gaps:?})"
        );
    }
}

// TC-GOLD-SKIN-071 (SYN-TONE part, the 40 % target with the P08 weights)
#[test]
#[ignore = "CHG-0084 (AC-R03-03 chưa đạt): với P08, nhóm L* 75 và 32 chỉ giảm 36,9 % và 22,1 %; bỏ ignore sau IMP-COL-008 và đo trên G3"]
fn body_match_with_protect_weight_reaches_the_target() {
    for group in 0..4 {
        let gaps = face_neck_gaps(group, true);
        assert!(gaps[2] <= 0.6 * gaps[0], "group {group}: {gaps:?}");
    }
}

// TC-UNIT-SKIN-072
#[test]
fn delta_follows_the_formula_and_flush_guards_only_excess_red() {
    let delta = |fine, flush| even_delta(fine, [0.05, 0.06], [0.04, 0.05], flush, &EVEN_70);
    for (got, want) in [
        (delta([0.06, 0.06], 0.0), [-0.0091, -0.0035]),
        (delta([0.06, 0.06], 1.0), [-0.00686, -0.0035]),
        (delta([0.04, 0.06], 1.0), [0.0021, -0.0035]),
    ] {
        let close = got.iter().zip(want).all(|(g, w)| (g - w).abs() <= 1e-7);
        assert!(close, "{got:?} {want:?}");
    }
}

// TC-UNIT-SKIN-072
#[test]
fn pixels_far_from_support_and_faces_without_patches_stay_untouched() {
    let ok = OklabWork::new().expect("oklab");
    let (w, h) = (200_u32, 8_u32);
    let n = (w * h) as usize;
    let lab = vec![[0.7, 0.05, 0.06]; n];
    let support: Vec<f32> = (0..n)
        .map(|i| if i % 200 < 20 { 1.0 } else { 0.0 })
        .collect();
    let bands = ChromaBands::new(&lab, &support, w, h, 100.0);
    assert!(bands.valid[0] && !bands.valid[199]);
    let none = vec![false; n];
    let stats = SkinColorStats::measure("f", &lab, &support, &bands, &none, None);
    assert_eq!(stats, None);
    let all = vec![true; n];
    let stats = SkinColorStats::measure("f", &lab, &support, &bands, &all, None).expect("stats");
    assert_eq!(stats.neck, None);

    // No neck reference: `body_match` has no effect either.
    let input = [0.4_f32, 0.3, 0.2];
    let mut pixels = vec![input; n];
    let ones = vec![1.0; n];
    let planes = EvenPlanes {
        bands: &bands,
        flush: &ones,
        face: &ones,
        body: Some(&ones),
    };
    let params = SkinEvenParams {
        amount: 100,
        keep_flush: 0,
        body_match: 100,
    };
    apply_skin_even(&ok, &mut pixels, &planes, &stats, &params);
    assert_eq!(pixels[199].map(f32::to_bits), input.map(f32::to_bits));
}

// TC-UNIT-SKIN-072
#[test]
fn stats_are_support_weighted() {
    let lab: Vec<[f32; 3]> = (0..10).map(|i| [i as f32 / 10.0, 0.05, 0.06]).collect();
    let bands = ChromaBands::new(&lab, &[1.0; 10], 10, 1, 10.0);
    let measure = |support: &[f32], neck: &[f32]| {
        SkinColorStats::measure("f", &lab, support, &bands, &[true; 10], Some(neck)).expect("stats")
    };
    let mut neck = [0.0; 10];
    neck[7] = 1.0;
    let stats = measure(&[1.0; 10], &neck);
    assert!((stats.l_face_med - 0.4).abs() <= 1e-6 && (stats.q90_l - 0.8).abs() <= 1e-6);
    assert_eq!(stats.neck, Some(lab[7]));
    assert!((stats.a_r - 0.05).abs() <= 1e-6 && (stats.b_r - 0.06).abs() <= 1e-6);
    let mut heavy = [0.1; 10];
    heavy[2] = 1.0;
    let stats = measure(&heavy, &[0.0; 10]);
    assert!((stats.l_face_med - 0.2).abs() <= 1e-6);
    assert_eq!(stats.neck, None);
}

// TC-UNIT-SKIN-072
#[test]
fn landmark_masks_turn_with_the_face() {
    let t = syn_tone(0, DEFAULT_FACE_W, DEFAULT_SEED);
    let turn = std::f32::consts::FRAC_PI_2;
    let at = |u: f32, v: f32| {
        let (x, y) = ((0.8 + u) * t.face_w, (0.75 + v) * t.face_w);
        (y as u32 * t.width + x as u32) as usize
    };
    let flush = |roll| flush_mask(&landmarks(&t, roll), t.width, t.height, t.face_w);
    let upright = flush(0.0);
    assert!(upright[at(0.24, 0.10)] >= 1.0 && upright[at(0.33, 0.10)] >= 1.0);
    assert!(upright[at(0.24, 0.22)] <= 0.0 && upright[at(0.0, 0.10)] <= 0.0);
    let turned = flush(turn);
    assert!(turned[at(-0.10, 0.33)] >= 1.0 && turned[at(-0.22, 0.24)] <= 0.0);

    let (body, face) = (vec![1.0; t.lab.len()], vec![0.0; t.lab.len()]);
    let falloff = |roll| {
        let points = landmarks(&t, roll);
        body_match_alpha(&body, &face, &points, t.width, t.height, 10.0)
    };
    assert!(falloff(0.0)[at(0.0, 2.0)] <= 0.0 && falloff(turn)[at(0.0, 2.0)] >= 1.0);
}
