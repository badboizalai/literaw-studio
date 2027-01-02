//! SPEC-R02 synthetic scene checks for the N15 blemish layer.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::unwrap_used
)]

#[allow(dead_code)]
#[path = "fixtures/syn_blem/scene.rs"]
mod syn_blem;

#[allow(dead_code, clippy::duplicate_mod)]
#[path = "fixtures/syn_skin/bands.rs"]
mod syn_skin_mod;
use syn_skin_mod::sample as syn_skin_sample;

#[allow(dead_code)]
#[path = "../../literaw-ai/src/face/regions.rs"]
mod regions;

use literaw_color::{
    measure::{Mt0, delta_e_2000},
    oklab::OklabWork,
};
use literaw_core::{
    analysis::mask_refine::FaceId,
    graph::{CacheKey, Roi},
    nodes::retouch::blemish::{BlemishInput, BlemishNode},
};
use literaw_retouch::{
    blemish::{
        BlemishKind, BlemishLayerParams, BlemishProposal, BlemishSpot,
        detect::{BlemishFace, detect},
        kinds::{ClassificationOptions, classify},
        level_defaults,
        source::{FaceGrid, SourceFace, choose_source},
    },
    heal::{CancelToken, CpuHealEngine, RoiImage},
    skin::{
        dark_circle::{apply_dark_circle, cheek_references, low_band},
        gauss::{fine_gaussian, normalized_gaussian},
        metrics::{FaceCrop, measure_skin},
    },
};
use syn_blem::{Region, Scene};

struct Running;

impl CancelToken for Running {
    fn is_cancelled(&self) -> bool {
        false
    }
}

// TC-GOLD-BLM-001 (low-density scene)
#[test]
fn sparse_blemishes_retain_cheek_texture_at_each_level() {
    let scores = [(448, 384.0), (640, 560.0)]
        .map(|(size, face_width)| (face_width, measure_sparse_blemishes(size, face_width)));
    for (face_width, levels) in scores {
        for (level, trs) in levels.into_iter().enumerate() {
            assert!(
                trs >= 0.95,
                "sparse cheek TRS {trs:.6} at W_f={face_width}, level {level}"
            );
        }
    }
}

#[allow(clippy::too_many_lines, clippy::cast_sign_loss)]
fn measure_sparse_blemishes(size: u32, face_width: f32) -> [f32; 4] {
    // Fixed before measurement. Positions and sigmas are in face widths.
    // Two inflamed spots and two dark marks on the cheeks, forehead and chin.
    // The last two columns are peak Oklab ΔL and CIELAB Δa*.
    let spots = [
        ([-0.225_f32, 0.055], 0.005_f32, -0.060, 8.0),
        ([0.245, 0.075], 0.008, -0.065, 0.0),
        ([0.075, -0.24], 0.005, -0.045, 7.0),
        ([-0.055, 0.30], 0.008, -0.055, 0.0),
    ];
    let (mut luminance, face_alpha) = syn_skin_sample(size, size, face_width, 2026);
    let mut redness: Vec<_> = luminance.iter().map(|&l| 10.0 + 3.0 * l).collect();
    let w = size as usize;
    for ([cx, cy], sigma, dl, da) in spots {
        for (i, (l, a)) in luminance.iter_mut().zip(&mut redness).enumerate() {
            let x = ((i % w) as f32 + 0.5 - size as f32 / 2.0) / face_width;
            let y = ((i / w) as f32 + 0.5 - size as f32 / 2.0) / face_width;
            let distance_sq = (x - cx).powi(2) + (y - cy).powi(2);
            let g = (-0.5 * distance_sq / sigma.powi(2)).exp();
            *l += dl * g;
            *a += da * g;
        }
    }
    let proposals = spots.map(|(xy, sigma, _, da)| {
        let [x, y] = xy.map(|v| 0.5 + v * face_width / size as f32);
        let kind = if da > 0.0 {
            BlemishKind::Acne
        } else {
            BlemishKind::DarkSpot
        };
        let face_id = "681ba787ef299dab";
        BlemishProposal {
            id: literaw_retouch::blemish::spot_id(face_id, x, y, kind),
            face_id: face_id.into(),
            x,
            y,
            r: std::f32::consts::SQRT_2 * sigma,
            kind,
            score: 1.0,
            keep_default: false,
            selected: false,
        }
    });
    let face_skin: Vec<_> = face_alpha
        .iter()
        .map(|&s| (255.0 * s).round() as u8)
        .collect();
    let face_owner: Vec<_> = face_skin
        .iter()
        .map(|&s| if s > 0 { 0 } else { 255 })
        .collect();
    let support: Vec<_> = face_skin
        .iter()
        .map(|&s| {
            let t = ((f32::from(s) / 255.0 - 0.3) / 0.4).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        })
        .collect();
    let protect = vec![0; face_skin.len()];
    let oklab = OklabWork::new().unwrap();
    let mt = Mt0::new().unwrap();
    let lab: Vec<_> = luminance
        .iter()
        .zip(redness)
        .map(|(&l, a)| synthetic_oklab(l, a, &oklab, &mt))
        .collect();
    let before: Vec<_> = lab
        .iter()
        .map(|p| oklab.to_work(p.map(f64::from)).map(|v| v as f32))
        .collect();
    let b1 = normalized_gaussian(&luminance, &support, size, size, 0.016 * face_width);
    let grid = FaceGrid {
        origin: [0; 2],
        size: [size; 2],
        frame_size: [size; 2],
        face_width,
    };
    let source = SourceFace {
        grid,
        oklab: &lab,
        b1: &b1,
        owner_index: 0,
        face_skin: &face_skin,
        face_owner: &face_owner,
        protect: &protect,
    };
    let image = RoiImage {
        w: size,
        h: size,
        px: before.as_flattened().to_vec(),
    };
    let input = BlemishInput {
        image: &image,
        grid,
        support: &support,
        input_key: CacheKey([0; 32]),
    };
    let region = Roi {
        x: 0,
        y: 0,
        w: size,
        h: size,
    };
    let landmarks = synthetic_landmarks(size, face_width);
    let node = BlemishNode::default();

    [0, 1, 2, 3].map(|level| {
        // Apply the level defaults to ground-truth labels so the N15 gate
        // measures a heal of each intended spot independently of detector recall.
        let defaults = level_defaults(level, None);
        let proposals = proposals.clone().map(|mut p| {
            p.selected = defaults.as_ref().is_some_and(|d| d.kinds.contains(&p.kind));
            p
        });
        let params = BlemishLayerParams {
            amount: 100,
            sensitivity: 50,
            keep_moles: true,
            keep_freckles: true,
            spots: approved_spots(&source, &proposals),
        };
        assert_eq!(
            params.spots.len(),
            proposals.iter().filter(|p| p.selected).count()
        );
        let prepared = node
            .prepare(input, &params, 100, true, &CpuHealEngine, &Running)
            .unwrap();
        let mut after = before.clone();
        prepared.apply(region, &mut after).unwrap();
        for spot in &params.spots {
            let i = (spot.y * size as f32) as usize * w + (spot.x * size as f32) as usize;
            assert!(
                delta_e_2000(mt.lab(before[i], 1.0), mt.lab(after[i], 1.0)) > 0.5,
                "level {level} did not visibly heal spot {}",
                spot.id
            );
        }
        let texture = measure_skin(
            "syn-blem-sparse",
            &FaceCrop {
                width: size,
                height: size,
                before: &before,
                after: &after,
                face_skin: &face_alpha,
                landmarks: &landmarks,
                face_width,
            },
        )
        .unwrap();
        assert!(texture.trs_reliable);
        println!(
            "sparse W_f={face_width}, level {level} ({} spots): TRS {:.6}",
            params.spots.len(),
            texture.trs
        );
        texture.trs
    })
}

// TC-GOLD-BLM-001 (SYN-BLEM)
#[test]
fn healed_spots_keep_clean_boundaries_and_cheek_texture() {
    for (size, face_width) in [(448, 384.0), (640, 560.0)] {
        measure_syn_blem(size, face_width);
    }
}

#[allow(clippy::too_many_lines)]
fn measure_syn_blem(size: u32, face_width: f32) {
    let scene = Scene::new(size, face_width);
    let w = scene.size;
    let region = Roi {
        x: 0,
        y: 0,
        w,
        h: w,
    };
    let grid = FaceGrid {
        origin: [0; 2],
        size: [w; 2],
        frame_size: [w; 2],
        face_width: scene.face_width,
    };
    let oklab = OklabWork::new().unwrap();
    let mt = Mt0::new().unwrap();
    let face_alpha: Vec<_> = scene
        .face_skin
        .iter()
        .zip(&scene.face_owner)
        .map(|(&alpha, &owner)| {
            if owner == 0 {
                f32::from(alpha) / 255.0
            } else {
                0.0
            }
        })
        .collect();
    let support: Vec<_> = face_alpha
        .iter()
        .zip(&scene.protect)
        .map(|(&alpha, &protect)| {
            let t = ((alpha - 0.3) / 0.4).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t) * (1.0 - f32::from(protect) / 255.0)
        })
        .collect();
    let lab: Vec<_> = scene
        .luminance
        .iter()
        .zip(&scene.redness)
        .map(|(&light, &red)| synthetic_oklab(light, red, &oklab, &mt))
        .collect();
    let before: Vec<_> = lab
        .iter()
        .map(|p| oklab.to_work(p.map(f64::from)).map(|v| v as f32))
        .collect();
    let image = RoiImage {
        w,
        h: w,
        px: before.as_flattened().to_vec(),
    };
    let b1 = normalized_gaussian(&scene.luminance, &support, w, w, 0.016 * scene.face_width);
    let source = SourceFace {
        grid,
        oklab: &lab,
        b1: &b1,
        owner_index: 0,
        face_skin: &scene.face_skin,
        face_owner: &scene.face_owner,
        protect: &scene.protect,
    };
    let spots = approved_spots(&source, &fixture_proposals(&scene));
    assert_eq!(spots.len(), 25, "expected every eligible SYN-BLEM spot");

    let mut params = BlemishLayerParams {
        amount: 100,
        sensitivity: 50,
        keep_moles: true,
        keep_freckles: true,
        spots,
    };
    let input = BlemishInput {
        image: &image,
        grid,
        support: &support,
        input_key: CacheKey([0; 32]),
    };
    let node = BlemishNode::default();
    let prepared = node
        .prepare(input, &params, 100, true, &CpuHealEngine, &Running)
        .unwrap();
    let mut after = before.clone();
    prepared.apply(region, &mut after).unwrap();

    let light_after: Vec<_> = after
        .iter()
        .map(|p| oklab.from_work(p.map(f64::from))[0] as f32)
        .collect();
    let delta_e: Vec<_> = before
        .iter()
        .zip(&after)
        .map(|(&a, &b)| delta_e_2000(mt.lab(a, 1.0), mt.lab(b, 1.0)))
        .collect();
    let delta_l: Vec<_> = light_after
        .iter()
        .zip(&scene.luminance)
        .map(|(a, b)| f64::from(a - b))
        .collect();
    let p_in = pore_band(&scene.luminance, &support, w, scene.face_width);
    let p_after = pore_band(&light_after, &support, w, scene.face_width);
    let mut healed = 0;
    let mut boundary_color = 0.0_f64;
    let mut boundary_light = 0.0_f64;
    let mut min_p_ratio = f64::INFINITY;
    let mut max_p_ratio = 0.0_f64;
    for spot in &params.spots {
        let (color, light, visible, p_ratio) =
            measure_spot(spot, &scene, &delta_e, &delta_l, &p_in, &p_after);
        boundary_color = boundary_color.max(color);
        boundary_light = boundary_light.max(light);
        min_p_ratio = min_p_ratio.min(p_ratio);
        max_p_ratio = max_p_ratio.max(p_ratio);
        healed += usize::from(visible);
    }
    assert!(healed >= 10, "insufficient visibly healed spots: {healed}");
    assert!(
        (0.7..=1.3).contains(&min_p_ratio) && (0.7..=1.3).contains(&max_p_ratio),
        "disk/ring E(P) ratio out of [0.7, 1.3]: [{min_p_ratio:.4}, {max_p_ratio:.4}]"
    );

    let landmarks = synthetic_landmarks(scene.size, scene.face_width);
    let face_crop = FaceCrop {
        width: w,
        height: w,
        before: &before,
        after: &after,
        face_skin: &face_alpha,
        landmarks: &landmarks,
        face_width: scene.face_width,
    };
    let (clean_l, _) = syn_skin_sample(w, w, scene.face_width, 2026);
    let clean_rgb: Vec<_> = clean_l
        .iter()
        .map(|&l| {
            let p = synthetic_oklab(l, 10.0 + 3.0 * l, &oklab, &mt);
            oklab.to_work(p.map(f64::from)).map(|v| v as f32)
        })
        .collect();
    let manual_oracle_rgb: Vec<_> = before
        .iter()
        .zip(&after)
        .zip(&clean_rgb)
        .map(|((&b, &p), &c)| {
            if b.map(f32::to_bits) == p.map(f32::to_bits) {
                b
            } else {
                c
            }
        })
        .collect();
    let manual = measure_skin("syn-blem", &face_crop).unwrap();
    let manual_oracle = measure_skin(
        "syn-blem",
        &FaceCrop {
            after: &manual_oracle_rgb,
            ..face_crop
        },
    )
    .unwrap();
    let full_oracle = measure_skin(
        "syn-blem",
        &FaceCrop {
            after: &clean_rgb,
            ..face_crop
        },
    )
    .unwrap();
    let manual_vs_clean = measure_skin(
        "syn-blem",
        &FaceCrop {
            before: &clean_rgb,
            after: &after,
            ..face_crop
        },
    )
    .unwrap();
    println!(
        "=== SYN-BLEM {size}x{size} W_f={face_width} ===\n  manual ({healed}/{}): max mean ΔE00 {boundary_color:.6}; crossing |ΔL| {boundary_light:.6}; disk/ring E(P) [{min_p_ratio:.4}, {max_p_ratio:.4}]; TRS {:.6}; oracle_disks {:.6}; oracle_full {:.6}; clean->after {:.6}; actual/oracle {:.6}",
        params.spots.len(),
        manual.trs,
        manual_oracle.trs,
        full_oracle.trs,
        manual_vs_clean.trs,
        manual.trs / manual_oracle.trs,
    );
    assert!(boundary_color <= 1.5, "boundary ΔE00 {boundary_color}");
    assert!(boundary_light <= 0.02, "boundary |ΔL| {boundary_light}");
    // CHG-0106 applies these gates to the dense SYN-BLEM fixture.
    assert!(manual.trs_reliable && manual_oracle.trs_reliable && manual_vs_clean.trs_reliable);
    assert!(
        manual.trs / manual_oracle.trs >= 0.98,
        "25 spots at W_f={face_width}: TRS below 98% of the clean-disk oracle"
    );
    assert!(
        manual_vs_clean.trs >= 0.95,
        "25 spots at W_f={face_width}: TRS vs clean below 0.95"
    );
    assert!(
        manual.trs >= 0.90,
        "25 spots at W_f={face_width}: TRS below 0.90"
    );

    // REQ-R02-18 gates texture retention at the default selections for each
    // level. Derive those selections from the production detector and classifier.
    let cie_lab: Vec<_> = before.iter().map(|&rgb| mt.lab(rgb, 1.0)).collect();
    let redness: Vec<_> = cie_lab.iter().map(|lab| lab[1] as f32).collect();
    let face = BlemishFace {
        face_id: FaceId(8),
        face_width: grid.face_width,
        owner_index: 0,
        origin: grid.origin,
        size: grid.size,
        frame_size: grid.frame_size,
        luminance: &scene.luminance,
        redness: &redness,
        face_skin: &scene.face_skin,
        face_owner: &scene.face_owner,
        protect: &scene.protect,
        under_eye_l: &scene.under_eye_l,
        under_eye_r: &scene.under_eye_r,
        hair: None,
    };
    let candidates = detect(&[face], params.sensitivity).unwrap();
    for (level, minimum_trs) in [(1, 0.97), (2, 0.93), (3, 0.93)] {
        let defaults = level_defaults(level, None).unwrap();
        let proposals = classify(
            face,
            &cie_lab,
            &candidates,
            &ClassificationOptions {
                auto_kinds: &defaults.kinds,
                fairness_passed: true,
                ..ClassificationOptions::default()
            },
        )
        .unwrap();
        params.spots = approved_spots(&source, &proposals);
        assert!(
            !params.spots.is_empty(),
            "no applied points at level {level}"
        );
        let prepared = node
            .prepare(input, &params, 100, true, &CpuHealEngine, &Running)
            .unwrap();
        let mut pixels = before.clone();
        prepared.apply(region, &mut pixels).unwrap();
        assert_ne!(pixels, before, "no heal at level {level}");
        check_heal_midpoint(&node, input, &params, region, &before, &pixels, &mt);
        let texture = measure_skin(
            "syn-blem",
            &FaceCrop {
                after: &pixels,
                ..face_crop
            },
        )
        .unwrap();
        assert!(
            texture.trs_reliable,
            "both cheeks must have measurable texture"
        );
        let oracle_spots: Vec<_> = before
            .iter()
            .zip(&pixels)
            .zip(&clean_rgb)
            .map(|((&b, &p), &c)| {
                if b.map(f32::to_bits) == p.map(f32::to_bits) {
                    b
                } else {
                    c
                }
            })
            .collect();
        let oracle = measure_skin(
            "syn-blem",
            &FaceCrop {
                after: &oracle_spots,
                ..face_crop
            },
        )
        .unwrap();
        let vs_clean = measure_skin(
            "syn-blem",
            &FaceCrop {
                before: &clean_rgb,
                after: &pixels,
                ..face_crop
            },
        )
        .unwrap();
        println!(
            "  level {level} ({} spots): TRS {:.6}; oracle_disks {:.6}; clean->after {:.6}; actual/oracle {:.6}",
            params.spots.len(),
            texture.trs,
            oracle.trs,
            vs_clean.trs,
            texture.trs / oracle.trs,
        );
        assert!(oracle.trs_reliable && vs_clean.trs_reliable);
        assert!(
            texture.trs / oracle.trs >= 0.98,
            "level {level} at W_f={face_width}: TRS below 98% of the clean-disk oracle"
        );
        assert!(
            vs_clean.trs >= 0.95,
            "level {level} at W_f={face_width}: TRS vs clean below 0.95"
        );
        assert!(
            texture.trs >= minimum_trs,
            "level {level} at W_f={face_width}: TRS below {minimum_trs}"
        );
    }
}

// TC-GOLD-BLM-002
#[test]
fn auto_defaults_match_the_level_and_context_matrix() {
    use BlemishKind::{Acne, DarkSpot};

    for context in [
        None,
        Some("elderly"),
        Some("newborn"),
        Some("mens"),
        Some("corporate"),
        Some("male"),
    ] {
        for level in 0..=3 {
            let expected = match (level, context) {
                (0, _) | (_, Some("newborn")) => None,
                (1, _) => Some((vec![Acne], None)),
                (_, Some("elderly")) => Some((vec![Acne, DarkSpot], Some(20))),
                (2, Some("mens" | "corporate" | "male")) => Some((vec![Acne], Some(30))),
                (3, Some("mens" | "corporate" | "male")) => Some((vec![Acne], Some(50))),
                (2, _) => Some((vec![Acne, DarkSpot], Some(30))),
                _ => Some((vec![Acne, DarkSpot], Some(50))),
            };
            assert_eq!(
                level_defaults(level, context).map(|d| (d.kinds, d.dark_circle)),
                expected,
                "level {level}, profile {context:?}",
            );
        }
    }
}

// TC-GOLD-BLM-002
fn check_heal_midpoint(
    node: &BlemishNode,
    input: BlemishInput<'_>,
    params: &BlemishLayerParams,
    region: Roi,
    before: &[[f32; 3]],
    full: &[[f32; 3]],
    mt: &Mt0,
) {
    let half = BlemishLayerParams {
        amount: 50,
        ..params.clone()
    };
    let prepared = node
        .prepare(input, &half, 100, true, &CpuHealEngine, &Running)
        .unwrap();
    let mut pixels = before.to_vec();
    prepared.apply(region, &mut pixels).unwrap();
    let max_de = before
        .iter()
        .zip(full)
        .zip(pixels)
        .map(|((a, b), got)| {
            let expected = std::array::from_fn(|c| f32::midpoint(a[c], b[c]));
            delta_e_2000(mt.lab(expected, 1.0), mt.lab(got, 1.0))
        })
        .fold(0.0, f64::max);
    println!("TC-GOLD-BLM-002: amount 50 vs linear midpoint, max ΔE00 {max_de:.6}");
    assert!(max_de <= 0.5, "amount 50 vs midpoint: ΔE00 {max_de:.6}");
}

// TC-GOLD-SKIN-041
#[test]
#[allow(clippy::too_many_lines)]
#[allow(clippy::many_single_char_names)]
fn dark_circles_lift_towards_each_cheek_and_keep_texture() {
    const W: u32 = 320;
    const H: u32 = 224;
    const FACE_W: f32 = 300.0;
    let work = OklabWork::new().unwrap();
    let mt = Mt0::new().unwrap();
    let cheeks = [[0.68_f32, 0.044, 0.049], [0.64, 0.041, 0.046]];
    let patches = [
        [[51.0, 145.0], [103.0, 145.0], [77.0, 190.0]],
        [[217.0, 145.0], [269.0, 145.0], [243.0, 190.0]],
    ];
    let mut masks = Vec::new();
    let mut lab = Vec::new();
    for i in 0..W * H {
        let [x, y] = [(i % W) as f32 + 0.5, (i / W) as f32 + 0.5];
        let side = usize::from(x >= W as f32 * 0.5);
        let eye_x = [77.0, 243.0][side];
        let r = ((x - eye_x) / 41.0).hypot((y - 64.0) / 24.0);
        let shadow = 1.0 - literaw_ai::parsing::smoothstep(0.6, 1.5, r);
        // Soft highlight, as in TC-UNIT-SKIN-041: a steeper one passes L_ref by 0.012 after re-blur.
        let bright = 0.14 * (1.0 - literaw_ai::parsing::smoothstep(0.0, 1.2, r));
        let texture = 0.011 * (x * 1.9).sin() * (y * 2.3).cos();
        let [l, a, b] = cheeks[side];
        lab.push([
            l - 0.11 * shadow + if side == 0 { bright } else { 0.0 } + texture,
            a * (1.0 - 0.30 * shadow),
            b * (1.0 - 0.30 * shadow),
        ]);
        let mut alpha = [0.0; 2];
        alpha[side] = 1.0 - literaw_ai::parsing::smoothstep(0.6, 1.25, r);
        masks.push(alpha);
    }
    let rgb: Vec<_> = lab
        .iter()
        .map(|p| work.to_work(p.map(f64::from)).map(|v| v as f32))
        .collect();
    let support = vec![1.0; lab.len()];
    let low = low_band(&lab, &support, W, H, FACE_W);
    let refs = cheek_references(
        &lab,
        &low,
        &support,
        [W, H],
        patches.each_ref().map(|p| &p[..]),
    )
    .unwrap();
    let under_eye_mean = |pixels: &[[f32; 3]]| {
        let (sum, count) = pixels.iter().zip(&masks).filter(|(_, a)| a[1] >= 1.0).fold(
            ([0.0; 3], 0_u32),
            |(sum, n), (&pixel, _)| {
                let lab = mt.lab(pixel, 1.0);
                (std::array::from_fn(|c| sum[c] + lab[c]), n + 1)
            },
        );
        sum.map(|v| v / f64::from(count))
    };
    let cheek = mt.lab(
        work.to_work(cheeks[1].map(f64::from)).map(|v| v as f32),
        1.0,
    );
    let gap = delta_e_2000(under_eye_mean(&rgb), cheek);
    let energy = |light: &[f32]| {
        let b0 = fine_gaussian(light, &support, W, H, 0.006 * FACE_W);
        light
            .iter()
            .zip(b0)
            .zip(&masks)
            .map(|((&l, b), a)| (l - b).abs() * (a[0] + a[1]))
            .sum::<f32>()
    };
    let initial_energy = energy(&lab.iter().map(|p| p[0]).collect::<Vec<_>>());
    for (amount, minimum_reduction) in [(0, 0.0), (50, 0.25), (100, 0.40)] {
        let mut pixels = rgb.clone();
        apply_dark_circle(&work, &mut pixels, &low, &masks, refs, amount, 1.0);
        let mean = under_eye_mean(&pixels);
        if amount == 0 {
            assert!(
                pixels
                    .iter()
                    .zip(&rgb)
                    .all(|(a, b)| a.map(f32::to_bits) == b.map(f32::to_bits))
            );
            continue;
        }
        let reduction = 1.0 - delta_e_2000(mean, cheek) / gap;
        let chroma = mean[1].hypot(mean[2]) / cheek[1].hypot(cheek[2]);
        let after: Vec<_> = pixels
            .iter()
            .map(|p| work.from_work(p.map(f64::from)).map(|v| v as f32))
            .collect();
        let after_low = low_band(&after, &support, W, H, FACE_W);
        let texture_ratio =
            energy(&after.iter().map(|p| p[0]).collect::<Vec<_>>()) / initial_energy;
        let mut bright_pixels = 0;
        let mut over = f32::MIN;
        for (i, alpha) in masks.iter().enumerate().filter(|(_, a)| a[0] + a[1] > 0.0) {
            let reference = refs[usize::from(alpha[1] > alpha[0])][0];
            let lift = after[i][0] - lab[i][0];
            if low[i][0] >= reference {
                bright_pixels += 1;
                assert!(lift.abs() <= 1e-5, "lift of bright pixel: {lift}");
            } else {
                over = over.max(after_low[i][0] - reference);
            }
            assert!((-1e-5..=0.10 + 1e-5).contains(&lift));
        }
        println!(
            "TC-GOLD-SKIN-041: amount {amount}, ΔE00 reduction {:.2}%, C* ratio {chroma:.4}, P ratio {texture_ratio:.4}",
            reduction * 100.0
        );
        println!("max after B1 - L_ref {over:.5}");
        assert!(over <= 0.01);
        assert!(bright_pixels > 0);
        assert!(reduction >= minimum_reduction);
        assert!(amount < 100 || chroma >= 0.8);
        assert!((texture_ratio - 1.0).abs() <= 0.03);
    }
}

fn fixture_proposals(scene: &Scene) -> Vec<BlemishProposal> {
    let w = scene.size;
    scene
        .spots
        .iter()
        .enumerate()
        .map(|(i, spot)| BlemishProposal {
            id: format!("{i:012x}"),
            face_id: "681ba787ef299dab".into(),
            x: (spot.x as f32 + 0.5) / w as f32,
            y: (spot.y as f32 + 0.5) / w as f32,
            r: std::f32::consts::SQRT_2 * spot.sigma / scene.face_width,
            kind: if spot.red {
                BlemishKind::Acne
            } else {
                BlemishKind::DarkSpot
            },
            score: 1.0,
            keep_default: spot.region != Region::Skin,
            selected: spot.region == Region::Skin,
        })
        .collect()
}

fn approved_spots(face: &SourceFace<'_>, proposals: &[BlemishProposal]) -> Vec<BlemishSpot> {
    proposals
        .iter()
        .filter(|p| p.selected)
        .filter_map(|p| {
            let src = choose_source(face, p, proposals)?;
            Some(BlemishSpot {
                id: p.id.clone(),
                x: p.x,
                y: p.y,
                r: p.r,
                kind: p.kind,
                selected: true,
                src: Some(src),
            })
        })
        .collect()
}

fn pore_band(luminance: &[f32], support: &[f32], w: u32, face_width: f32) -> Vec<f32> {
    let base = fine_gaussian(luminance, support, w, w, 0.006 * face_width);
    luminance.iter().zip(base).map(|(&l, b0)| l - b0).collect()
}

fn measure_spot(
    spot: &BlemishSpot,
    scene: &Scene,
    delta_e: &[f64],
    delta_l: &[f64],
    p_in: &[f32],
    p_after: &[f32],
) -> (f64, f64, bool, f64) {
    let w = scene.size as usize;
    let radius_at = |index: usize| {
        let x = (index % w) as f32 + 0.5 - spot.x * w as f32;
        let y = (index / w) as f32 + 0.5 - spot.y * w as f32;
        x.hypot(y) / (spot.r * scene.face_width)
    };
    let mut sum = 0.0;
    let mut count = 0;
    let mut crossing = 0.0_f64;
    let mut visible = false;
    let (mut disk_e, mut disk_n) = (0.0_f64, 0u32);
    let (mut ring_e, mut ring_n) = (0.0_f64, 0u32);
    for (i, &difference) in delta_e.iter().enumerate() {
        let radius = radius_at(i);
        visible |= radius <= 1.0 && difference > 0.5;
        if radius < 1.6 {
            disk_e += f64::from(p_after[i]).powi(2);
            disk_n += 1;
        } else if radius <= 2.6 {
            ring_e += f64::from(p_in[i]).powi(2);
            ring_n += 1;
        }
        if (1.4..=1.8).contains(&radius) {
            sum += difference;
            count += 1;
            if radius < 1.6 {
                // The SYN-BLEM rings lie strictly inside the frame.
                for next in [i - 1, i + 1, i - w, i + w] {
                    if radius_at(next) >= 1.6 {
                        crossing = crossing.max((delta_l[i] - delta_l[next]).abs());
                    }
                }
            }
        }
    }
    assert!(count > 0, "each spot must sample the boundary ring");
    assert!(
        disk_n > 0 && ring_n > 0,
        "each spot must sample disk and ring"
    );
    let p_ratio = (disk_e / f64::from(disk_n)) / (ring_e / f64::from(ring_n));
    (sum / f64::from(count), crossing, visible, p_ratio)
}

fn synthetic_landmarks(size: u32, face_width: f32) -> [[f32; 2]; 478] {
    use regions::{FACE_OVAL, SKIN_PATCH_LEFT, SKIN_PATCH_RIGHT};

    // Match the landmark geometry used by the existing SYN-SKIN TRS tests.
    let at = |x: f32, y: f32| [x, y].map(|v| size as f32 / 2.0 + v * face_width);
    let mut landmarks = [at(0.0, 0.0); 478];
    for (i, &index) in FACE_OVAL.iter().enumerate() {
        let (dx, dy) = (i as f32 * std::f32::consts::TAU / FACE_OVAL.len() as f32).sin_cos();
        landmarks[usize::from(index)] = at(0.5 * dx, -0.54 * dy);
    }
    for (patch, side) in [(SKIN_PATCH_LEFT, 1.0), (SKIN_PATCH_RIGHT, -1.0)] {
        for (&index, [x, y]) in patch.iter().zip([[0.17, 0.0], [0.3, 0.03], [0.2, 0.15]]) {
            landmarks[usize::from(index)] = at(side * x, y);
        }
    }
    landmarks
}

fn synthetic_oklab(light: f32, red: f32, oklab: &OklabWork, mt: &Mt0) -> [f32; 3] {
    // SYN-BLEM specifies Oklab L and Lab D50 a*. Keep L and Oklab b fixed
    // while solving for the Oklab a that realizes the supplied Lab a*.
    let mut low = -0.05_f32;
    let mut high = 0.2_f32;
    for _ in 0..20 {
        let mid = f32::midpoint(low, high);
        let rgb = oklab.to_work([f64::from(light), f64::from(mid), 0.024]);
        if mt.lab(rgb.map(|v| v as f32), 1.0)[1] < f64::from(red) {
            low = mid;
        } else {
            high = mid;
        }
    }
    [light, f32::midpoint(low, high), 0.024]
}
