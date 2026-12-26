// T-P05-02 — self-tests of the SPEC-P05 synthetic sets (inputs of TC-GOLD-TONE-001…005).
#![allow(
    clippy::float_cmp,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::unwrap_used
)]
use golden_gen::syn_edge::{EdgeKind, syn_edge};
use golden_gen::syn_exp::syn_exp;
use golden_gen::syn_hl::syn_hl;
use golden_gen::syn_skin::{skin_patches, skin_portrait};
use golden_gen::syn_wb::{Illuminant, syn_wb};
use literaw_color::cct::{cct_duv_from_xy, planck_xy};
use literaw_color::oklab::{OklabWork, lch_from_lab};
use literaw_color::primaries::xyz_to_xy;
use sha2::{Digest, Sha256};

fn sha<'a>(values: impl IntoIterator<Item = &'a f32>) -> Vec<u8> {
    let mut h = Sha256::new();
    for v in values {
        h.update(v.to_le_bytes());
    }
    h.finalize().to_vec()
}

fn sha_all(seed: u64) -> [Vec<u8>; 5] {
    let wb = syn_wb(seed).unwrap();
    let hl = syn_hl(seed);
    let edge = syn_edge(EdgeKind::Vertical, 96, 64, 0.1, seed);
    let exp = syn_exp(seed);
    let portrait = skin_portrait(seed).unwrap();
    [
        sha(wb.cases.iter().flat_map(|c| &c.mosaic)),
        sha(hl.iter().flat_map(|c| &c.mosaic)),
        sha(edge.rgb.as_flattened()),
        sha(exp.iter().flat_map(|c| c.rgb.as_flattened())),
        sha(portrait.rgb.as_flattened()),
    ]
}

#[test]
fn same_seed_same_sha256_and_other_seed_differs() {
    let (a, b, c) = (sha_all(7), sha_all(7), sha_all(8));
    assert_eq!(a, b);
    for (x, y) in a.iter().zip(&c) {
        assert_ne!(x, y);
    }
}

// TC-GOLD-TONE-001 — the hand-typed CIE tables land on the published white points.
#[test]
fn illuminant_chromaticities_match_cie() {
    let want = [
        (Illuminant::D50, 0.34567, 0.35850),
        (Illuminant::D65, 0.31271, 0.32902),
        (Illuminant::D75, 0.29902, 0.31485),
        (Illuminant::F2, 0.37208, 0.37529),
        (Illuminant::F11, 0.38052, 0.37713),
    ];
    for (ill, x, y) in want {
        let xy = xyz_to_xy(ill.white_xyz(0.0).unwrap()).unwrap();
        assert!(
            (xy.x - x).abs() < 2e-3 && (xy.y - y).abs() < 2e-3,
            "{ill:?}: {xy:?}"
        );
    }
}

// TC-GOLD-TONE-001 — 12 illuminants × 3 Duv offsets, applied to the spectrum itself.
#[test]
fn wb_set_covers_illuminants_and_duv() {
    let set = syn_wb(1).unwrap();
    assert_eq!(set.cases.len(), 36);
    let base = cct_duv_from_xy(planck_xy(5000.0)).1;
    for duv in [-0.01, 0.0, 0.01] {
        let xyz = Illuminant::Blackbody(5000).white_xyz(duv).unwrap();
        let got = cct_duv_from_xy(xyz_to_xy(xyz).unwrap()).1;
        assert!((got - base - duv).abs() < 2e-4, "{duv}: {got}");
    }
    let n = set.width * set.height;
    for c in &set.cases {
        assert_eq!(c.mosaic.len(), n);
        assert!(c.mosaic.iter().all(|&v| (0.0..=1.0).contains(&v)));
        assert!(c.mosaic.contains(&1.0), "no clipped region");
        assert!(c.neutral[1] == 1.0 && c.neutral[0] > 0.0 && c.neutral[2] > 0.0);
    }
    let skin = set.skin_mask.iter().filter(|&&m| m).count();
    assert_eq!(skin * 10, n * 4, "skin covers 40 % of the frame");
}

// TC-GOLD-TONE-002
#[test]
fn hl_variants_clip_exactly_that_many_channels_at_each_peak() {
    let set = syn_hl(1);
    let counts: Vec<usize> = set.iter().map(|c| c.clipped_channels).collect();
    assert_eq!(counts, [1, 2, 3]);
    for c in &set {
        for region in 0..c.regions {
            let most =
                c.gt.iter()
                    .zip(&c.region)
                    .filter(|(_, r)| **r == region)
                    .map(|(p, _)| p.iter().filter(|&&v| v > 1.0).count())
                    .max()
                    .unwrap();
            assert_eq!(most, c.clipped_channels, "region {region}");
        }
        for (g, k) in c.gt.iter().zip(&c.clipped) {
            assert_eq!(*k, g.map(|v| v.min(1.0)));
        }
        assert_eq!(c.mosaic.len(), c.width * c.height);
    }
}

// TC-GOLD-TONE-003
#[test]
fn edge_sides_are_minus_4_and_plus_2_ev_around_grey() {
    for kind in [EdgeKind::Vertical, EdgeKind::Circle, EdgeKind::Diagonal30] {
        let e = syn_edge(kind, 300, 200, 0.0, 1);
        for (i, p) in e.rgb.iter().enumerate() {
            let d = e.distance(i % 300, i / 300);
            if d.abs() > 1.0 {
                let ev = f64::from(p[1] / 0.18).log2();
                let want = if d > 0.0 { 2.0 } else { -4.0 };
                assert!((ev - want).abs() < 1e-5, "{kind:?} {d} {ev}");
            }
        }
    }
}

// TC-GOLD-TONE-003 (noise texture 0.1 EV on each side)
#[test]
fn edge_noise_is_a_tenth_of_a_stop() {
    let e = syn_edge(EdgeKind::Vertical, 256, 256, 0.1, 3);
    let ev: Vec<f64> = (0..256 * 256)
        .filter(|&i| e.distance(i % 256, i / 256) > 0.0)
        .map(|i| f64::from(e.rgb[i][1] / 0.18).log2() - 2.0)
        .collect();
    let mean = ev.iter().sum::<f64>() / ev.len() as f64;
    let sd = (ev.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / ev.len() as f64).sqrt();
    assert!((sd - 0.1).abs() < 0.005, "{sd}");
}

// TC-INT-TONE-003 (inputs)
#[test]
fn exposure_set_has_known_key() {
    let set = syn_exp(1);
    assert_eq!(set.len(), 10 * 6 + 3);
    assert_eq!(set.iter().filter(|c| c.intentional_key).count(), 3);
    for c in &set {
        let log_mean = c
            .rgb
            .iter()
            .map(|p| f64::from(p[1] / 0.18).log2())
            .sum::<f64>()
            / c.rgb.len() as f64;
        assert!((log_mean - c.key_ev).abs() < 1e-4, "{} {log_mean}", c.scene);
    }
}

// TC-GOLD-TONE-005
#[test]
fn skin_patches_stay_in_their_oklab_ranges() {
    let ok = OklabWork::new().unwrap();
    let p = skin_patches().unwrap();
    assert_eq!((p.skin.len(), p.grey.len(), p.saturated.len()), (64, 8, 64));
    let lch = |rgb: [f32; 3]| lch_from_lab(ok.from_work(rgb.map(f64::from)));
    for &c in &p.skin {
        let [l, chroma, h] = lch(c);
        let h = h.to_degrees();
        assert!((0.449..=0.901).contains(&l), "L {l}");
        assert!((0.0399..=0.1201).contains(&chroma), "C {chroma}");
        assert!((39.9..=76.1).contains(&h), "h {h}");
    }
    assert!(p.grey.iter().all(|&c| lch(c)[1] < 1e-3));
    let saturated = |&c: &[f32; 3]| (0.149..=0.301).contains(&lch(c)[1]);
    assert!(p.saturated.iter().all(saturated));
}

// TC-GOLD-TONE-004
#[test]
fn portrait_mask_marks_skin_coloured_pixels() {
    let ok = OklabWork::new().unwrap();
    let p = skin_portrait(1).unwrap();
    let share = p.skin_mask.iter().filter(|&&m| m).count() as f64 / p.rgb.len() as f64;
    assert!((0.15..0.6).contains(&share), "{share}");
    for (c, _) in p.rgb.iter().zip(&p.skin_mask).filter(|(_, m)| **m) {
        let [_, chroma, h] = lch_from_lab(ok.from_work(c.map(f64::from)));
        assert!((40.0..=76.0).contains(&h.to_degrees()) && chroma > 0.039);
    }
}
