//! `skin_redness` (AC-R03-04). Red until T-R03-06: replace the stand-in below with the
//! real function and drop `#[ignore]`.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::unimplemented,
    unused_variables
)]

use literaw_color::{measure::Mt0, oklab::OklabWork};
use literaw_retouch::{skin::gauss::fine_gaussian, tone::SkinRednessParams};
use literaw_testkit::syn_tone::{DEFAULT_FACE_W, DEFAULT_SEED, SynTone, syn_tone};

/// Stand-in for `skin_redness` on the fixture's Oklab planes (`w = face alpha`).
fn skin_redness(t: &SynTone, params: &SkinRednessParams) -> Vec<[f32; 3]> {
    unimplemented!("T-R03-06: skin_redness")
}

fn run(t: &SynTone, amount: u8) -> Vec<[f32; 3]> {
    skin_redness(
        t,
        &SkinRednessParams {
            amount,
            keep_flush: 0,
        },
    )
}

/// Share of the known red excess removed over the pixels picked by `keep`.
fn removed(t: &SynTone, out: &[[f32; 3]], keep: impl Fn(usize) -> bool) -> f64 {
    let (mut cut, mut excess) = (0.0, 0.0);
    for i in (0..t.lab.len()).filter(|&i| t.red_a[i] > 0.0 && keep(i)) {
        cut += f64::from(t.lab[i][1] - out[i][1]);
        excess += f64::from(t.red_a[i]);
    }
    cut / excess
}

fn mean_hue_deg(t: &SynTone, lab: &[[f32; 3]]) -> f64 {
    let (mut a, mut b) = (0.0, 0.0);
    for (p, _) in lab.iter().zip(&t.face).filter(|&(_, &f)| f >= 1.0) {
        a += f64::from(p[1]);
        b += f64::from(p[2]);
    }
    b.atan2(a).to_degrees()
}

// TC-UNIT-SKIN-073
#[test]
#[ignore = "T-R03-06: skin_redness chưa hiện thực"]
fn removes_most_but_not_all_red_and_keeps_lightness() {
    for group in 0..4 {
        let t = syn_tone(group, DEFAULT_FACE_W, DEFAULT_SEED);
        let out = run(&t, 100);
        assert_eq!(out.len(), t.lab.len());
        let all = removed(&t, &out, |_| true);
        assert!((0.5..=0.9).contains(&all), "group {group}: removed {all}");
        assert!(removed(&t, &out, |i| t.vessel[i]) >= 0.5);
        let half = removed(&t, &run(&t, 50), |_| true);
        assert!(half > 0.0 && half < all);
        assert!((mean_hue_deg(&t, &out) - mean_hue_deg(&t, &t.lab)).abs() <= 2.0);
        for ((after, before), &face) in out.iter().zip(&t.lab).zip(&t.face) {
            assert!((after[0] - before[0]).abs() <= 1e-6, "L changed");
            assert!(after[1] <= before[1], "a was raised");
            if face <= 0.0 {
                assert_eq!(after.map(f32::to_bits), before.map(f32::to_bits));
            }
        }
    }
}

// TC-UNIT-SKIN-073
#[test]
#[ignore = "T-R03-06: skin_redness chưa hiện thực"]
fn skin_without_red_is_bit_identical() {
    let mut t = syn_tone(1, DEFAULT_FACE_W, DEFAULT_SEED);
    t.lab.fill([0.67, 0.0546, 0.0651]);
    for (after, before) in run(&t, 100).iter().zip(&t.lab) {
        assert_eq!(after.map(f32::to_bits), before.map(f32::to_bits));
    }
}

// TC-GOLD-SKIN-072 (CHG-0088 counterexample)
#[test]
#[allow(clippy::expect_used)]
fn thin_vessel_detail_bounds_redness_reduction() {
    let face_w = 1000_u32;
    let center = face_w as usize / 2;
    let mut vessel = vec![0.0; face_w as usize];
    vessel[center - 1..=center + 1].fill(1.0);
    let support = vec![1.0; vessel.len()];
    let detail = fine_gaussian(&vessel, &support, face_w, 1, 0.004 * face_w as f32);

    // The row is a cross-section of a straight vessel. The additive redness is
    // 0.035, and the clean background a ranges from 0.0499 to 0.0501.
    // A baseline that excludes the vessel is at least 0.0499. The correction
    // gain is at most 0.85 even with every protection and redness gate at 1.
    let added = 0.035;
    let max_cut = 0.85 * (detail[center] * added + 0.0002);
    let upper_oklab = max_cut / added;

    let ok = OklabWork::new().expect("Oklab");
    let mt = Mt0::new().expect("Lab D50");
    let a_star = |a: f32| mt.mt1(ok.to_work([0.67, f64::from(a), 0.06]).map(|c| c as f32))[1];
    let upper_lab = [0.0499, 0.05, 0.0501]
        .map(|clean| {
            let red = clean + added;
            (a_star(red) - a_star(red - max_cut)) / (a_star(red) - a_star(clean))
        })
        .into_iter()
        .fold(0.0_f64, f64::max);

    eprintln!(
        "W_f={face_w}, vessel 3 px: ceiling {:.2}% Oklab a, {:.2}% Lab D50 a*",
        100.0 * upper_oklab,
        100.0 * upper_lab
    );
    assert!(upper_oklab < 0.5 && upper_lab < 0.5);
}
