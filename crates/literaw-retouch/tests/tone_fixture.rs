//! SYN-TONE fixture: deterministic, and it carries the faults the R03 ACs name.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::expect_used
)]

use literaw_color::{
    measure::{Mt0, delta_e_2000},
    oklab::OklabWork,
};
use literaw_testkit::syn_tone::{DEFAULT_FACE_W, DEFAULT_SEED, GROUPS_L_STAR, SynTone, syn_tone};

fn mean_lab(t: &SynTone, alpha: &[f32]) -> [f64; 3] {
    let (ok, mt) = (OklabWork::new().expect("oklab"), Mt0::new().expect("mt0"));
    let mut sum = [0.0; 3];
    let mut n = 0.0;
    for (p, _) in t.lab.iter().zip(alpha).filter(|&(_, &a)| a >= 1.0) {
        let work = ok.to_work(p.map(f64::from)).map(|c| c as f32);
        for (s, c) in sum.iter_mut().zip(mt.lab(work, 1.0)) {
            *s += c;
        }
        n += 1.0;
    }
    sum.map(|s| s / n)
}

#[test]
fn syn_tone_is_deterministic_with_fixed_hashes() {
    let hashes = [0, 1, 2, 3].map(|g| syn_tone(g, DEFAULT_FACE_W, DEFAULT_SEED).fnv1a());
    assert_eq!(
        hashes,
        [
            0x0ba3_ef07_e86f_673b,
            0x0585_8b84_6cd9_472b,
            0x94d6_04b9_3149_7844,
            0xc846_9b4a_9b50_f3c7,
        ],
        "{hashes:#018x?}"
    );
    assert_ne!(syn_tone(0, DEFAULT_FACE_W, 1).fnv1a(), hashes[0]);
}

#[test]
fn syn_tone_has_monk_lightness_neck_step_and_faults() {
    for (group, l_star) in GROUPS_L_STAR.into_iter().enumerate() {
        let t = syn_tone(group, DEFAULT_FACE_W, DEFAULT_SEED);
        let (face, neck) = (mean_lab(&t, &t.face), mean_lab(&t, &t.neck));
        let de = delta_e_2000(face, neck);
        eprintln!("group {group}: face {face:?} neck {neck:?} de {de}");
        assert!(
            (face[0] - f64::from(l_star)).abs() <= 2.0,
            "{group}: {face:?}"
        );
        assert!((6.8..=7.2).contains(&de), "group {group}: face-neck {de}");
        assert!(face[0] > neck[0], "face is lighter than the neck");
        assert!(t.red_a.iter().any(|&r| r > 0.0));
        assert!(t.vessel.iter().any(|&v| v));
        assert!(t.regions.iter().all(|r| r.iter().any(|&v| v)));
        // Body skin reaches beyond 4·face_h below the chin (far arm).
        let far = (t.chin_y + 4.0 * t.face_h) as u32 + 1;
        assert!(far < t.height);
        assert!(t.body[(far * t.width + t.width / 2) as usize] > 0.0);
    }
}
