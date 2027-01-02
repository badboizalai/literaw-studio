//! Run with cargo test --release -p literaw-retouch --bench blemish -- --ignored --nocapture --test-threads=1.
//! CPU reference only: no GPU tier (A/B/C) is measured here.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::unwrap_used
)]

#[path = "../../literaw-testkit/tests/fixtures/syn_blem/scene.rs"]
mod syn_blem;

use std::{hint::black_box, time::Instant};

use literaw_ai::face::FaceId;
use literaw_color::oklab::OklabWork;
use literaw_core::{
    graph::{CacheKey, Roi},
    nodes::retouch::blemish::{BlemishInput, BlemishNode},
};
use literaw_retouch::{
    blemish::{
        BlemishKind, BlemishLayerParams, BlemishProposal, BlemishSpot,
        detect::{BlemishFace, detect},
        source::{FaceGrid, SourceFace, choose_source},
    },
    heal::{CancelToken, CpuHealEngine, RoiImage},
    skin::{
        dark_circle::{apply_dark_circle, low_band},
        gauss::normalized_gaussian,
    },
};

struct Running;

impl CancelToken for Running {
    fn is_cancelled(&self) -> bool {
        false
    }
}

/// p95 in ms over `samples` runs, after one warm-up.
fn p95(label: &str, samples: usize, mut run: impl FnMut()) -> f64 {
    run();
    let mut ms: Vec<_> = (0..samples)
        .map(|_| {
            let start = Instant::now();
            run();
            start.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    ms.sort_by(f64::total_cmp);
    let p95 = ms[(ms.len() * 95).div_ceil(100) - 1];
    println!("{label}: p95 {p95:.2} ms ({samples} samples)");
    p95
}

fn blemish_face(scene: &syn_blem::Scene, id: u64) -> BlemishFace<'_> {
    BlemishFace {
        face_id: FaceId(id),
        face_width: scene.face_width,
        owner_index: 0,
        origin: [932, 432],
        size: [scene.size; 2],
        frame_size: [4096, 2732],
        luminance: &scene.luminance,
        redness: &scene.redness,
        face_skin: &scene.face_skin,
        face_owner: &scene.face_owner,
        protect: &scene.protect,
        under_eye_l: &scene.under_eye_l,
        under_eye_r: &scene.under_eye_r,
        hair: None,
    }
}

fn grid(size: u32, face_width: f32) -> FaceGrid {
    FaceGrid {
        origin: [0; 2],
        size: [size; 2],
        frame_size: [size; 2],
        face_width,
    }
}

/// One face crop with everything the heal layer reads, and `count` approved spots.
struct Heal {
    size: u32,
    face_width: f32,
    image: RoiImage,
    support: Vec<f32>,
    lab: Vec<[f32; 3]>,
    pixels: Vec<[f32; 3]>,
    params: BlemishLayerParams,
}

impl Heal {
    fn new(size: u32, face_width: f32, count: usize) -> Self {
        let scene = syn_blem::Scene::new(size, face_width);
        let work = OklabWork::new().unwrap();
        let lab: Vec<_> = scene.luminance.iter().map(|&l| [l, 0.044, 0.048]).collect();
        let pixels: Vec<_> = lab
            .iter()
            .map(|p| work.to_work(p.map(f64::from)).map(|v| v as f32))
            .collect();
        let support: Vec<_> = scene
            .face_skin
            .iter()
            .map(|&a| f32::from(a) / 255.0)
            .collect();
        let b1 = normalized_gaussian(&scene.luminance, &support, size, size, 0.016 * face_width);
        // The 40 labelled spots, then a second set half a row lower.
        let proposals: Vec<_> = [0.0, 0.07 * face_width]
            .iter()
            .flat_map(|&dy| scene.spots.iter().map(move |spot| (spot, dy)))
            .enumerate()
            .map(|(i, (spot, dy))| BlemishProposal {
                id: format!("{i:012x}"),
                face_id: "681ba787ef299dab".into(),
                x: (spot.x as f32 + 0.5) / size as f32,
                y: (spot.y as f32 + dy + 0.5) / size as f32,
                r: std::f32::consts::SQRT_2 * spot.sigma / face_width,
                kind: BlemishKind::Acne,
                score: 1.0,
                keep_default: false,
                selected: true,
            })
            .collect();
        let source = SourceFace {
            grid: grid(size, face_width),
            oklab: &lab,
            b1: &b1,
            owner_index: 0,
            face_skin: &scene.face_skin,
            face_owner: &scene.face_owner,
            protect: &scene.protect,
        };
        let spots: Vec<_> = proposals
            .iter()
            .filter_map(|p| {
                let src = choose_source(&source, p, &proposals)?;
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
            .take(count)
            .collect();
        assert_eq!(spots.len(), count);
        Self {
            size,
            face_width,
            image: RoiImage {
                w: size,
                h: size,
                px: pixels.as_flattened().to_vec(),
            },
            support,
            lab,
            pixels,
            params: BlemishLayerParams {
                amount: 100,
                sensitivity: 50,
                keep_moles: true,
                keep_freckles: true,
                spots,
            },
        }
    }

    fn run(&self, node: &BlemishNode, params: &BlemishLayerParams) {
        let input = BlemishInput {
            image: &self.image,
            grid: grid(self.size, self.face_width),
            support: &self.support,
            input_key: CacheKey([0; 32]),
        };
        let prepared = node
            .prepare(input, params, 100, true, &CpuHealEngine, &Running)
            .unwrap();
        let mut out = self.pixels.clone();
        let region = Roi {
            x: 0,
            y: 0,
            w: self.size,
            h: self.size,
        };
        prepared.apply(region, &mut out).unwrap();
        black_box(out);
    }
}

/// Both under-eye windows of one face, `0.22 W_f × 0.12 W_f` each, fully masked.
struct Eyes {
    size: [u32; 2],
    pixels: Vec<[f32; 3]>,
    lab: Vec<[f32; 3]>,
    alpha: Vec<[f32; 2]>,
}

impl Eyes {
    fn new(face: &Heal) -> Self {
        let size = [0.44, 0.12].map(|v| (v * face.face_width) as u32);
        let n = (size[0] * size[1]) as usize;
        Self {
            size,
            pixels: face.pixels[..n].to_vec(),
            lab: face.lab[..n].to_vec(),
            alpha: vec![[1.0, 0.0]; n],
        }
    }

    fn low(&self, face_width: f32) -> Vec<[f32; 3]> {
        let support = vec![1.0; self.lab.len()];
        low_band(&self.lab, &support, self.size[0], self.size[1], face_width)
    }

    fn apply(&self, work: &OklabWork, low: &[[f32; 3]]) {
        let mut out = self.pixels.clone();
        let cheek = [[0.75, 0.044, 0.048]; 2];
        apply_dark_circle(work, &mut out, low, &self.alpha, cheek, 50, 1.0);
        black_box(out);
    }
}

// TC-PERF-BLM-001
#[test]
#[ignore = "measure this budget in a release build"]
fn one_face_from_24mp() {
    // 6000×4000 L0, face width 1500 px. Sample the face crop at L1.
    let scene = syn_blem::Scene::new(1136, 750.0);
    let face = blemish_face(&scene, 1);
    let ms = p95("CPU detect, 24 MP, one face", 20, || {
        let candidates = detect(black_box(&[face]), 50).unwrap();
        assert!(!candidates.is_empty());
        black_box(candidates);
    });
    assert!(ms <= 1200.0, "CPU detection p95 exceeded 1200 ms");
}

// TC-PERF-BLM-001
#[test]
#[ignore = "measure this budget in a release build"]
fn six_faces_from_45mp() {
    // 8192×5464 L0, face width 1200 px, sampled at L1. One crop stands for all six.
    let scene = syn_blem::Scene::new(912, 600.0);
    let faces: Vec<_> = (1..=6).map(|id| blemish_face(&scene, id)).collect();
    let total = p95("CPU detect, 45 MP, six faces (total)", 20, || {
        for face in &faces {
            black_box(detect(&[*face], 50).unwrap());
        }
    });
    assert!(
        total <= 6.0 * 1200.0,
        "CPU detection exceeded 1200 ms a face"
    );
}

// TC-PERF-BLM-002
#[test]
#[ignore = "measure this budget in a release build"]
fn heal_toggle_and_dark_circle_preview_on_24mp() {
    // Preview level L1: W_f 750 px.
    let face = Heal::new(1136, 750.0, 50);
    let heal = p95("CPU heal 50 spots, preview", 20, || {
        face.run(&BlemishNode::default(), &face.params);
    });
    let node = BlemishNode::default();
    face.run(&node, &face.params);
    let mut params = face.params.clone();
    // §5 has no CPU budget for the toggle: report only.
    p95("CPU toggle one spot to frame, warm cache", 20, || {
        params.spots[0].selected = !params.spots[0].selected;
        face.run(&node, &params);
    });
    let work = OklabWork::new().unwrap();
    let eyes = Eyes::new(&face);
    let low = eyes.low(face.face_width);
    let dark = p95("CPU dark_circle, preview", 20, || eyes.apply(&work, &low));
    assert!(heal <= 900.0, "CPU heal preview p95 exceeded 900 ms");
    assert!(dark <= 40.0, "CPU dark_circle preview p95 exceeded 40 ms");
}

// TC-PERF-BLM-002
#[test]
#[ignore = "measure this budget in a release build"]
fn export_layers_on_24mp_and_45mp() {
    // R02 layers only: decode, the rest of the chain and encode are not included.
    let work = OklabWork::new().unwrap();
    let export = |label, faces: &[(&Heal, usize)]| {
        p95(label, 5, || {
            for &(face, times) in faces {
                let eyes = Eyes::new(face);
                for _ in 0..times {
                    face.run(&BlemishNode::default(), &face.params);
                    eyes.apply(&work, &eyes.low(face.face_width));
                }
            }
        })
    };
    let one = Heal::new(2272, 1500.0, 50);
    let ms = export("CPU R02 layers, 24 MP export, one face", &[(&one, 1)]);
    // 50 spots over six faces: two with 9 spots and four with 8.
    let (nine, eight) = (Heal::new(1824, 1200.0, 9), Heal::new(1824, 1200.0, 8));
    export(
        "CPU R02 layers, 45 MP export, six faces",
        &[(&nine, 2), (&eight, 4)],
    );
    assert!(ms <= 3000.0, "CPU 24 MP R02 export layers exceeded 3 s");
}
