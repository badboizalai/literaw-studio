//! SPEC-R02 LoG parity on deterministic synthetic skin.
#![allow(clippy::cast_precision_loss)]

use std::{hint::black_box, time::Instant};

#[allow(clippy::cast_possible_truncation, clippy::expect_used)]
mod demosaic_util;
#[allow(dead_code)]
#[path = "../../literaw-testkit/tests/fixtures/syn_blem/scene.rs"]
mod syn_blem;

use literaw_core::analysis::mask_refine::FaceId;
use literaw_gpu::nodes::retouch_blemish::BlemishLog;
use literaw_retouch::{
    blemish::{
        detect::{BlemishFace, detect, detect_gpu},
        kinds::{ClassificationOptions, classify},
    },
    skin::gauss::normalized_gaussian,
};

fn face(scene: &syn_blem::Scene) -> BlemishFace<'_> {
    BlemishFace {
        face_id: FaceId(8),
        face_width: scene.face_width,
        owner_index: 0,
        origin: [19, 31],
        size: [scene.size; 2],
        frame_size: [scene.size + 92, scene.size + 56],
        luminance: &scene.luminance,
        redness: &scene.redness,
        face_skin: &scene.face_skin,
        face_owner: &scene.face_owner,
        protect: &scene.protect,
        under_eye_l: &scene.under_eye_l,
        under_eye_r: &scene.under_eye_r,
        hair: Some(&scene.hair),
    }
}

fn lab(scene: &syn_blem::Scene) -> Vec<[f64; 3]> {
    scene
        .luminance
        .iter()
        .zip(&scene.redness)
        .map(|(&l, &a)| [f64::from(l) * 100.0, f64::from(a), 12.0])
        .collect()
}

// TC-UNIT-BLM-002
#[test]
fn syn_blem_proposal_ids_and_order_match_cpu_and_repeat() {
    let Some((device, queue)) = demosaic_util::gpu() else {
        eprintln!("SKIP TC-UNIT-BLM-002: no compute adapter");
        return;
    };
    let gpu = BlemishLog::new(&device, &queue);
    let scene = syn_blem::Scene::new(640, 560.0);
    let input = face(&scene);
    let lab = lab(&scene);
    let options = ClassificationOptions::default();
    let cpu = detect(&[input], options.sensitivity).unwrap();
    let proposals = classify(input, &lab, &cpu, &options).unwrap();
    assert!(proposals.len() >= 20);
    let ids: Vec<_> = proposals.iter().map(|p| &p.id).collect();
    for _ in 0..2 {
        let candidates = detect_gpu(&[input], options.sensitivity, &gpu).unwrap();
        assert!(
            cpu == candidates,
            "CPU/GPU candidate values or order differ"
        );
        let proposals = classify(input, &lab, &candidates, &options).unwrap();
        assert_eq!(ids, proposals.iter().map(|p| &p.id).collect::<Vec<_>>());
    }
    println!(
        "TC-UNIT-BLM-002: {} proposal IDs match in order on both GPU runs",
        ids.len()
    );
}

// TC-UNIT-BLM-002
#[test]
fn all_five_signed_log_planes_match_cpu_within_1e_4() {
    let Some((device, queue)) = demosaic_util::gpu() else {
        eprintln!("SKIP TC-UNIT-BLM-002: no compute adapter");
        return;
    };
    let gpu = BlemishLog::new(&device, &queue);
    let scene = syn_blem::Scene::new(640, 560.0);
    let w = scene.size as usize;
    let support: Vec<_> = scene
        .face_skin
        .iter()
        .zip(&scene.face_owner)
        .map(|(&skin, &owner)| {
            let t = ((f32::from(skin) / 255.0 - 0.3) / (0.7 - 0.3)).clamp(0.0, 1.0);
            if owner == 0 {
                t * t * (3.0 - 2.0 * t)
            } else {
                0.0
            }
        })
        .collect();
    let sigmas = [0.003, 0.005, 0.008, 0.012, 0.018].map(|s| s * scene.face_width);
    for (plane, sign) in [(&scene.luminance, 1.0), (&scene.redness, -1.0)] {
        let blur =
            |values, sigma| normalized_gaussian(values, &support, scene.size, scene.size, sigma);
        let signal: Vec<_> = plane
            .iter()
            .zip(blur(plane, 0.08 * scene.face_width))
            .map(|(&p, b)| p - b)
            .collect();
        let smooth = sigmas.map(|sigma| blur(&signal, sigma));
        let scale = sigmas.map(|sigma| sign * sigma.powi(2));
        let got = gpu
            .responses(
                [scene.size; 2],
                std::array::from_fn(|k| smooth[k].as_slice()),
                scale,
            )
            .unwrap();
        let mut max_error = 0.0_f64;
        assert_eq!(got.len(), w * w * sigmas.len());
        for (k, response) in got.chunks_exact(w * w).enumerate() {
            for (i, &value) in response.iter().enumerate() {
                let (x, y) = (i % w, i / w);
                let expected = if x == 0 || y == 0 || x == w - 1 || y == w - 1 {
                    0.0
                } else {
                    let p = &smooth[k];
                    let neighbors: f64 = [i - 1, i + 1, i - w, i + w]
                        .into_iter()
                        .map(|j| f64::from(p[j]))
                        .sum();
                    f64::from(scale[k]) * (neighbors - 4.0 * f64::from(p[i]))
                };
                let error = (f64::from(value) - expected).abs();
                assert!(error <= 1e-4, "scale {k}, pixel {i}: error {error}");
                max_error = max_error.max(error);
            }
        }
        println!("TC-UNIT-BLM-002: max absolute response error {max_error:e} (sign {sign})");
    }
}

// TC-UNIT-BLM-002
#[test]
fn extrema_break_ties_by_scale_then_row_order() {
    let Some((device, queue)) = demosaic_util::gpu() else {
        eprintln!("SKIP TC-UNIT-BLM-002: no compute adapter");
        return;
    };
    let gpu = BlemishLog::new(&device, &queue);
    let mut valley = [0.0; 35];
    valley[16..18].fill(-2.0);
    let flat = [0.0; 35];
    let peaks = gpu
        .extrema([7, 5], [&valley, &valley, &flat, &flat, &valley], [1.0; 5])
        .unwrap();
    assert_eq!(peaks, [vec![16], vec![], vec![], vec![], vec![16]]);
}

// TC-UNIT-BLM-002
#[test]
fn extrema_keep_neighbors_across_gpu_strips() {
    let Some((device, queue)) = demosaic_util::gpu() else {
        eprintln!("SKIP TC-UNIT-BLM-002: no compute adapter");
        return;
    };
    let gpu = BlemishLog::new(&device, &queue);
    let (width, height) = (1024, 1440);
    let flat = vec![0.0; width * height];
    let mut valley = flat.clone();
    // The 64 MB working set puts the first strip boundary at row 1416.
    let earlier = 1415 * width + 500;
    let later = 1416 * width + 500;
    let independent = 1416 * width + 600;
    for i in [earlier, later, independent] {
        valley[i] = -2.0;
    }
    let peaks = gpu
        .extrema(
            [1024, 1440],
            [&valley, &flat, &flat, &flat, &flat],
            [1.0; 5],
        )
        .unwrap();
    assert_eq!(
        peaks,
        [vec![earlier, independent], vec![], vec![], vec![], vec![]]
    );
}

// TC-PERF-BLM-001 (local LoG, filtering and kind measurement)
#[test]
#[ignore = "measure in release mode and compare the hardware tier separately"]
fn benchmark_24mp_one_face_and_45mp_six_faces() {
    let Some((device, queue)) = demosaic_util::gpu() else {
        eprintln!("SKIP TC-PERF-BLM-001: no compute adapter");
        return;
    };
    let gpu = BlemishLog::new(&device, &queue);
    let scene = syn_blem::Scene::new(1136, 750.0);
    let input = BlemishFace {
        hair: None,
        ..face(&scene)
    };
    let single = [BlemishFace {
        origin: [932, 432],
        frame_size: [3000, 2000],
        ..input
    }];
    let group: [BlemishFace<'_>; 6] = std::array::from_fn(|index| {
        let face = u32::try_from(index).unwrap();
        BlemishFace {
            face_id: FaceId(u64::from(face) + 1),
            origin: [300 + face % 3 * scene.size, 200 + face / 3 * scene.size],
            frame_size: [4128, 2752],
            ..input
        }
    });
    let lab = lab(&scene);
    let options = ClassificationOptions::default();
    for (label, faces) in [
        ("24 MP, 1 face", single.as_slice()),
        ("45 MP, 6 faces", group.as_slice()),
    ] {
        let run = || {
            let candidates = detect_gpu(black_box(faces), options.sensitivity, &gpu).unwrap();
            for &input in faces {
                let proposals = classify(input, &lab, &candidates, &options).unwrap();
                assert!(!proposals.is_empty());
                black_box(proposals);
            }
        };
        run();
        let mut samples: Vec<_> = (0..20)
            .map(|_| {
                let start = Instant::now();
                run();
                start.elapsed().as_secs_f64() * 1000.0
            })
            .collect();
        samples.sort_by(f64::total_cmp);
        println!(
            "TC-PERF-BLM-001: {label}, L1 W_f=750 px, median {:.2} ms, p95 {:.2} ms (20 samples)",
            f64::midpoint(samples[9], samples[10]),
            samples[18],
        );
    }
}
