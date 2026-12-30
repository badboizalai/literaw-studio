//! SPEC-R04 T-R04-04 CPU reference tests for `teeth_whiten` (TC-UNIT-TEETH-001).
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::expect_used,
    clippy::float_cmp,
    clippy::many_single_char_names,
    clippy::similar_names
)]

use literaw_color::{
    measure::{Mt0, delta_e_2000},
    oklab::OklabWork,
};
use literaw_retouch::features::{
    CapHit, FeatureSkip, FeatureStats, RegionStats, TeethInput, TeethWhitenParams, TeethWhitener,
    gamut_map_chroma,
};
use proptest::prelude::*;

struct Lab {
    oklab: OklabWork,
    mt: Mt0,
}

impl Lab {
    fn new() -> Self {
        Self {
            oklab: OklabWork::new().expect("oklab"),
            mt: Mt0::new().expect("mt0"),
        }
    }

    /// MT-1 Lab D50 of an Oklab pixel.
    fn of(&self, px: [f32; 3]) -> [f64; 3] {
        self.mt
            .mt1(self.oklab.to_work(px.map(f64::from)).map(|c| c as f32))
    }

    /// Oklab pixel whose MT-1 Lab D50 equals `target` (fixed-point iteration, checked).
    fn pixel(&self, target: [f64; 3]) -> [f32; 3] {
        let mut ok = [(target[0] + 16.0) / 116.0, 0.0, 0.0];
        for _ in 0..2000 {
            let got = self.of(ok.map(|c| c as f32));
            ok[0] += (target[0] - got[0]) / 200.0;
            ok[1] += (target[1] - got[1]) / 600.0;
            ok[2] += (target[2] - got[2]) / 600.0;
        }
        let px = ok.map(|c| c as f32);
        let got = self.of(px);
        for (g, t) in got.iter().zip(target) {
            assert!((g - t).abs() < 0.05, "target {target:?} got {got:?}");
        }
        px
    }

    fn region(&self, pixels: &[[f32; 3]], mask: &[f32]) -> Region {
        let labs: Vec<_> = pixels
            .iter()
            .zip(mask)
            .filter(|&(_, &m)| m >= 0.5)
            .map(|(&p, _)| self.of(p))
            .collect();
        let n = labs.len() as f64;
        let mean = |c: usize| labs.iter().map(|p| p[c]).sum::<f64>() / n;
        let mut ls: Vec<f64> = labs.iter().map(|p| p[0]).collect();
        ls.sort_by(f64::total_cmp);
        let (a, b) = (mean(1), mean(2));
        Region {
            l: mean(0),
            l95: ls[((0.95 * n).ceil() as usize).clamp(1, ls.len()) - 1],
            b,
            c: a.hypot(b),
            h: b.atan2(a).to_degrees(),
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Region {
    l: f64,
    l95: f64,
    b: f64,
    c: f64,
    h: f64,
}

/// Degrees outside the allowed `[60°, 105°]` hue range; 0 when chroma is too low to matter.
fn hue_violation(r: Region) -> f64 {
    if r.c < 3.0 {
        0.0
    } else {
        (60.0 - r.h).max(r.h - 105.0).max(0.0)
    }
}

/// Contract §5 teeth rows, including "already violating input must not get worse".
fn cap_violation(before: Region, after: Region) -> Option<String> {
    const EPS: f64 = 1e-4;
    let b_floor = if before.b > 3.0 {
        before.b.min((0.35 * before.b).max(3.0))
    } else {
        f64::NEG_INFINITY
    };
    let ok = after.l95 <= before.l95.max(92.0) + EPS
        && after.l - before.l <= 10.0 + EPS
        && after.b >= b_floor - EPS
        && hue_violation(after) <= hue_violation(before) + EPS;
    (!ok).then(|| format!("before={before:?} after={after:?}"))
}

fn median(mut v: Vec<f32>) -> f32 {
    v.sort_by(f32::total_cmp);
    let n = v.len();
    0.5 * (v[(n - 1) / 2] + v[n / 2])
}

fn stats_for(pixels: &[[f32; 3]], mask: &[f32], iod_px: f32) -> FeatureStats {
    let sel: Vec<[f32; 3]> = pixels
        .iter()
        .zip(mask)
        .filter(|&(_, &m)| m >= 0.5)
        .map(|(&p, _)| p)
        .collect();
    let teeth = (!sel.is_empty()).then(|| {
        let a_med = median(sel.iter().map(|p| p[1]).collect());
        RegionStats {
            l_med: median(sel.iter().map(|p| p[0]).collect()),
            a_med,
            b_med: median(sel.iter().map(|p| p[2]).collect()),
            sigma_a: 1.4826 * median(sel.iter().map(|p| (p[1] - a_med).abs()).collect()),
            area_px: sel.len() as f32,
            ..RegionStats::default()
        }
    });
    FeatureStats {
        face_id: "0123456789abcdef".into(),
        iod_px,
        sclera: None,
        iris: None,
        teeth,
        lips: None,
        iris_lambda_lut: [1.0; 101],
        vesselness: Vec::new(),
    }
}

struct Scene {
    w: u32,
    h: u32,
    pixels: Vec<[f32; 3]>,
    teeth: Vec<f32>,
    mouth: Vec<f32>,
    gum_idx: Vec<usize>,
    stats: FeatureStats,
}

impl Scene {
    fn input(&self) -> TeethInput<'_> {
        TeethInput {
            width: self.w,
            height: self.h,
            teeth: &self.teeth,
            mouth_inner: &self.mouth,
            low_confidence: false,
        }
    }

    fn run(&self, whitener: &TeethWhitener, amount: u8, opacity: f32) -> Vec<[f32; 3]> {
        let mut out = self.pixels.clone();
        let report = whitener
            .apply(
                &self.stats,
                &mut out,
                &self.input(),
                TeethWhitenParams { amount },
                opacity,
            )
            .expect("apply");
        assert_eq!(report.skipped, None);
        out
    }
}

/// SYN-TEETH (contract §8): dark mouth cavity, a red gum band and 7 teeth. The teeth mask leaks
/// one row into the gum, as the heuristic M04 mask can.
fn syn_teeth(lab: &Lab, l_star: f64, b_star: f64) -> Scene {
    let (w, h) = (92_u32, 40_u32);
    // Hue ~85° for yellowish teeth; neutral a* for the bluish set.
    let tooth = lab.pixel([l_star, 0.09 * b_star.max(0.0), b_star]);
    let gum = lab.pixel([52.0, 28.0, 14.0]);
    let cavity = lab.pixel([14.0, 8.0, 4.0]);
    let skin = lab.pixel([62.0, 14.0, 18.0]);

    let n = (w * h) as usize;
    let mut pixels = vec![skin; n];
    let (mut teeth, mut mouth) = (vec![0.0_f32; n], vec![0.0_f32; n]);
    let mut gum_idx = Vec::new();
    for y in 4..36_u32 {
        for x in 4..88_u32 {
            let i = (y * w + x) as usize;
            mouth[i] = 1.0;
            pixels[i] = cavity;
            if y < 12 {
                pixels[i] = gum;
                gum_idx.push(i);
                if y == 11 {
                    teeth[i] = 1.0;
                }
            } else if y < 28 && (x - 4) % 12 != 11 {
                let mut p = tooth;
                p[1] += (((x * 17 + y * 31) % 7) as f32 - 3.0) * 0.0005;
                // Natural shading: the mouth corners are darker.
                p[0] -= 0.001 * (x as f32 - 46.0).abs();
                pixels[i] = p;
                teeth[i] = 1.0;
            }
        }
    }
    let stats = stats_for(&pixels, &teeth, 100.0);
    Scene {
        w,
        h,
        pixels,
        teeth,
        mouth,
        gum_idx,
        stats,
    }
}

// TC-UNIT-TEETH-001: every §5 cap over the slider grid × SYN-TEETH, gum protection, mask bounds.
#[test]
fn teeth_caps_hold_and_gum_is_protected_on_the_slider_grid() {
    let lab = Lab::new();
    let whitener = TeethWhitener::new().expect("whitener");
    for l_star in [70.0, 80.0, 88.0] {
        for b_star in [8.0, 15.0, 25.0] {
            let scene = syn_teeth(&lab, l_star, b_star);
            let before = lab.region(&scene.pixels, &scene.teeth);
            for opacity in [0.5, 1.0] {
                for amount in (0..=100).step_by(10) {
                    let ctx = format!("L*={l_star} b*={b_star} amount={amount} op={opacity}");
                    let out = scene.run(&whitener, amount, opacity);
                    let after = lab.region(&out, &scene.teeth);
                    if let Some(v) = cap_violation(before, after) {
                        panic!("{ctx}: {v}");
                    }
                    for &i in &scene.gum_idx {
                        let de = delta_e_2000(lab.of(scene.pixels[i]), lab.of(out[i]));
                        assert!(de <= 1.0, "{ctx}: gum pixel {i} ΔE00={de}");
                    }
                    for (i, (a, b)) in scene.pixels.iter().zip(&out).enumerate() {
                        if scene.teeth[i] == 0.0 {
                            assert_eq!(a.map(f32::to_bits), b.map(f32::to_bits), "{ctx}: {i}");
                        }
                        assert!(b[0] >= a[0], "{ctx}: pixel {i} darkened");
                    }
                    if amount == 100 {
                        assert!(after.b < before.b - 1.0, "{ctx}: {before:?} {after:?}");
                        assert!(after.l > before.l, "{ctx}: {before:?} {after:?}");
                    }
                }
            }
        }
    }
}

// TC-UNIT-TEETH-001: §3.5 formulas on a mid-tone tooth that touches no cap; shading order is kept.
#[test]
fn teeth_candidate_follows_the_contract_formula() {
    let lab = Lab::new();
    let whitener = TeethWhitener::new().expect("whitener");
    let scene = syn_teeth(&lab, 70.0, 15.0);
    let out = scene.run(&whitener, 50, 1.0);
    let teeth = scene.stats.teeth.expect("teeth stats");
    // Inside a tooth, at the centre and at a corner of the mouth.
    let (centre, corner) = (20 * 92 + 46, 20 * 92 + 8);
    for i in [centre, corner] {
        let [l, a, b] = scene.pixels[i];
        let b_fl = (0.35 * teeth.b_med).max(0.006);
        let want = [
            (l * 2.0_f32.powf(0.085)).min(l + 0.043),
            a * 0.85,
            b_fl + (b - b_fl) * 0.7,
        ];
        for (got, want) in out[i].iter().zip(want) {
            assert!((got - want).abs() < 1e-6, "{i}: {:?} {want:?}", out[i]);
        }
    }
    assert!(out[corner][0] < out[centre][0]);
}

// TC-UNIT-TEETH-001: teeth that are already neutral/blue keep Oklab b bit-exactly.
#[test]
fn bluish_teeth_keep_oklab_b() {
    let lab = Lab::new();
    let whitener = TeethWhitener::new().expect("whitener");
    for l_star in [70.0, 80.0, 88.0] {
        let scene = syn_teeth(&lab, l_star, -1.0);
        for amount in [10, 50, 100] {
            let out = scene.run(&whitener, amount, 1.0);
            for (a, b) in scene.pixels.iter().zip(&out) {
                assert_eq!(
                    a[2].to_bits(),
                    b[2].to_bits(),
                    "L*={l_star} amount={amount}"
                );
            }
            assert_ne!(scene.pixels, out, "lightness must still change");
        }
    }
}

// TC-UNIT-TEETH-001: erosion of 0.01·IOD leaves the mask rim untouched.
#[test]
fn mask_rim_is_eroded_by_one_percent_of_iod() {
    let whitener = TeethWhitener::new().expect("whitener");
    let (w, h) = (20_u32, 20_u32);
    let pixels = vec![[0.75_f32, 0.004, 0.04]; 400];
    let mut teeth = vec![0.0_f32; 400];
    for y in 4..16 {
        for x in 4..16 {
            teeth[y * 20 + x] = 1.0;
        }
    }
    let mut out = pixels.clone();
    whitener
        .apply(
            &stats_for(&pixels, &teeth, 200.0),
            &mut out,
            &TeethInput {
                width: w,
                height: h,
                teeth: &teeth,
                mouth_inner: &[1.0; 400],
                low_confidence: false,
            },
            TeethWhitenParams { amount: 100 },
            1.0,
        )
        .expect("apply");
    for y in 0..20 {
        for x in 0..20 {
            let inside = (6..14).contains(&x) && (6..14).contains(&y);
            assert_eq!(out[y * 20 + x] != pixels[0], inside, "({x}, {y})");
        }
    }
}

// TC-UNIT-TEETH-001: missing/empty mouth, teeth < 5 % of the mouth or low confidence → skip.
#[test]
fn hidden_or_untrusted_teeth_are_skipped_with_a_reason() {
    let lab = Lab::new();
    let whitener = TeethWhitener::new().expect("whitener");
    let scene = syn_teeth(&lab, 75.0, 15.0);
    let n = scene.pixels.len();
    let mouth_area = scene.mouth.iter().filter(|&&m| m >= 0.5).count();
    let keep = |count: usize| {
        let mut left = count;
        let mut mask = scene.teeth.clone();
        for m in &mut mask {
            if *m > 0.0 {
                if left == 0 {
                    *m = 0.0;
                } else {
                    left -= 1;
                }
            }
        }
        mask
    };
    let below = keep(mouth_area / 20 - 1);
    let above = keep(mouth_area / 20 + 1);
    let zeros = vec![0.0_f32; n];

    let run = |teeth: &[f32], mouth_inner: &[f32], low_confidence: bool| {
        let mut out = scene.pixels.clone();
        let report = whitener
            .apply(
                &stats_for(&scene.pixels, &scene.teeth, 100.0),
                &mut out,
                &TeethInput {
                    width: scene.w,
                    height: scene.h,
                    teeth,
                    mouth_inner,
                    low_confidence,
                },
                TeethWhitenParams { amount: 100 },
                1.0,
            )
            .expect("skip is not an error");
        if report.skipped.is_some() {
            assert_eq!(out, scene.pixels);
            assert!(report.cap_hits.is_empty());
        }
        report.skipped
    };

    let not_visible = Some(FeatureSkip::TeethNotVisible);
    let low = Some(FeatureSkip::AiLowConfidence);
    assert_eq!(run(&below, &scene.mouth, false), not_visible);
    assert_eq!(run(&above, &scene.mouth, false), None);
    assert_eq!(run(&zeros, &scene.mouth, true), not_visible);
    assert_eq!(run(&scene.teeth, &zeros, false), not_visible);
    assert_eq!(run(&scene.teeth, &[], false), low);
    assert_eq!(run(&[], &scene.mouth, false), low);
    assert_eq!(run(&scene.teeth, &scene.mouth, true), low);

    let mut out = scene.pixels.clone();
    let bad = TeethInput {
        teeth: &scene.teeth[1..],
        ..scene.input()
    };
    let params = TeethWhitenParams { amount: 100 };
    assert!(
        whitener
            .apply(&scene.stats, &mut out, &bad, params, 1.0)
            .is_err()
    );
}

// TC-UNIT-TEETH-001: slider 0 or opacity 0 is a bit-exact identity.
#[test]
fn zero_amount_or_opacity_is_identity() {
    let lab = Lab::new();
    let whitener = TeethWhitener::new().expect("whitener");
    let scene = syn_teeth(&lab, 80.0, 15.0);
    assert_eq!(scene.run(&whitener, 0, 1.0), scene.pixels);
    assert_eq!(scene.run(&whitener, 100, 0.0), scene.pixels);
}

// TC-UNIT-TEETH-001: input above L* 92 is not brightened past its own P95; caps are reported.
#[test]
fn over_ceiling_input_is_not_made_worse() {
    let lab = Lab::new();
    let whitener = TeethWhitener::new().expect("whitener");
    let scene = syn_teeth(&lab, 95.0, 10.0);
    let before = lab.region(&scene.pixels, &scene.teeth);
    assert!(before.l95 > 92.0);
    let mut out = scene.pixels.clone();
    let report = whitener
        .apply(
            &scene.stats,
            &mut out,
            &scene.input(),
            TeethWhitenParams { amount: 100 },
            1.0,
        )
        .expect("apply");
    let after = lab.region(&out, &scene.teeth);
    assert_eq!(cap_violation(before, after), None);
    assert!(report.cap_hits.iter().any(|h| h.0 == CapHit::TeethLMax));
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 2048,
        failure_persistence: None,
        ..ProptestConfig::default()
    })]

    // TC-UNIT-TEETH-001: §5 caps hold for arbitrary in-gamut teeth colours, spread and masks.
    #[test]
    fn proptest_teeth_hard_caps_hold(
        // Integer ranges mapped to floats: proptest 1.12 float_samplers has a known assertion bug.
        l in 350_u32..=1180,
        a in -40_i32..=60,
        b in -40_i32..=120,
        spread in 0_u32..=80,
        alpha in 50_u32..=100,
        amount in 0_u8..=100,
        opacity in 0_u8..=100,
    ) {
        let lab = Lab::new();
        let whitener = TeethWhitener::new().expect("whitener");
        let pixels: Vec<[f32; 3]> = (0..96_u32)
            .map(|i| {
                let t = ((i * 37) % 96) as f32 / 95.0 - 0.5;
                let s = spread as f32 / 1000.0;
                let (l, a, b) = gamut_map_chroma(
                    l as f32 / 1000.0 + s * t,
                    a as f32 / 1000.0 + 0.1 * s * t,
                    b as f32 / 1000.0 + 0.3 * s * t,
                );
                [l, a, b]
            })
            .collect();
        let teeth = vec![alpha as f32 / 100.0; 96];
        let mut out = pixels.clone();
        whitener
            .apply(
                &stats_for(&pixels, &teeth, 80.0),
                &mut out,
                &TeethInput {
                    width: 12,
                    height: 8,
                    teeth: &teeth,
                    mouth_inner: &[1.0; 96],
                    low_confidence: false,
                },
                TeethWhitenParams { amount },
                f32::from(opacity) / 100.0,
            )
            .expect("apply");
        let v = cap_violation(lab.region(&pixels, &teeth), lab.region(&out, &teeth));
        prop_assert!(v.is_none(), "{v:?}");
        for px in &out {
            let rgb = lab.oklab.to_work(px.map(f64::from));
            prop_assert!(rgb.iter().all(|&c| c >= -1e-6), "{rgb:?}");
        }
    }
}
