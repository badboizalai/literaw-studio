//! `skin_redness` (AC-R03-04). Red until T-R03-06: replace the stand-in below with the
//! real function and drop `#[ignore]`.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::unimplemented,
    unused_variables
)]

use literaw_retouch::tone::SkinRednessParams;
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
