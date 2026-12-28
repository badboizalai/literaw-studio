#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]

#[path = "../../literaw-testkit/tests/fixtures/syn_skin/bands.rs"]
mod syn_skin;

use literaw_ai::face::FaceId;
use literaw_color::{
    cat::bradford_xy,
    measure::xyz_to_lab,
    oklab::OklabWork,
    primaries::{D50_XY, D65_XY, REC2020, mat_mul, mat_vec},
};
use literaw_retouch::blemish::{
    BlemishKind::{self, Acne, DarkSpot, FreckleField, Mole, Scar},
    BlemishProposal,
    detect::{BlemishCandidate, BlemishFace, Channel, detect},
    kinds::{ClassificationOptions, classify},
    spot_id,
};

const SIZE: [u32; 2] = [512, 448];
const ORIGIN: [u32; 2] = [19, 31];
const FRAME: [u32; 2] = [740, 500];
const FACE_WIDTH: f32 = 512.0;
const FACE_ID: FaceId = FaceId(42);
const SKIN_TONES: [[f64; 3]; 3] = [[43.0, 13.0, 17.0], [58.0, 16.0, 23.0], [73.0, 11.0, 18.0]];

#[derive(Clone, Copy)]
struct Label {
    center: [u32; 2],
    kind: BlemishKind,
    sigma: [f64; 2],
    delta: [f64; 3],
}

fn freckle(x: u32, y: u32) -> Label {
    Label {
        center: [x, y],
        kind: FreckleField,
        sigma: [1.54; 2],
        delta: [-7.0, 0.0, 0.5],
    }
}

fn labels() -> Vec<Label> {
    let mut labels = Vec::new();
    for y in [125, 200, 275] {
        for (x, kind, sigma, delta) in [
            (130, Acne, [3.2; 2], [-0.7, 8.5, 0.0]),
            (220, DarkSpot, [3.2; 2], [-8.2, 0.6, 3.0]),
            // This mole also satisfies the redness rule.
            (310, Mole, [5.0; 2], [-26.0, 7.0, 3.0]),
            (400, Scar, [3.0, 7.3], [-11.0, 0.0, 0.0]),
        ] {
            labels.push(Label {
                center: [x, y],
                kind,
                sigma,
                delta,
            });
        }
    }
    for row in 0..5 {
        for col in 0..6 {
            labels.push(freckle(238 + 8 * col, 315 + 8 * row));
        }
    }
    labels
}

struct Scene {
    lab: Vec<[f64; 3]>,
    luminance: Vec<f32>,
    redness: Vec<f32>,
    skin: Vec<u8>,
    owner: Vec<u8>,
    clear: Vec<u8>,
}

impl Scene {
    #[allow(clippy::expect_used)]
    fn new(labels: &[Label], tone: [f64; 3], exposure: f64) -> Self {
        let (texture, support) = syn_skin::sample(SIZE[0], SIZE[1], FACE_WIDTH, 2026);
        let mut lab: Vec<_> = texture
            .into_iter()
            .map(|l| [tone[0] + 5.0 * (f64::from(l) - 0.62), tone[1], tone[2]])
            .collect();
        for label in labels {
            let extent = (5.0 * label.sigma[0].max(label.sigma[1])).ceil() as u32;
            let [cx, cy] = label.center;
            for y in cy - extent..=cy + extent {
                for x in cx - extent..=cx + extent {
                    let dx = f64::from(cx.abs_diff(x)) / label.sigma[0];
                    let dy = f64::from(cy.abs_diff(y)) / label.sigma[1];
                    let weight = (-0.5 * (dx * dx + dy * dy)).exp();
                    for (channel, delta) in
                        lab[(y * SIZE[0] + x) as usize].iter_mut().zip(label.delta)
                    {
                        *channel += weight * delta;
                    }
                }
            }
        }

        let white = D50_XY.to_xyz().expect("D50 reference white");
        let to_work = mat_mul(
            &REC2020.xyz_to_rgb().expect("valid Rec.2020 matrix"),
            &bradford_xy(D50_XY, D65_XY).expect("D50 to D65 adaptation"),
        );
        let oklab = OklabWork::new().expect("valid Oklab transform");
        let mut luminance = Vec::with_capacity(lab.len());
        let mut redness = Vec::with_capacity(lab.len());
        for pixel in &mut lab {
            // Convert the fixture colors to linear XYZ before applying exposure.
            let f_y = (pixel[0] + 16.0) / 116.0;
            let cie = [f_y + pixel[1] / 500.0, f_y, f_y - pixel[2] / 200.0];
            let xyz = std::array::from_fn(|i| {
                let f = cie[i];
                let knee = 6.0_f64 / 29.0;
                let relative = if f > knee {
                    f.powi(3)
                } else {
                    3.0 * knee.powi(2) * (f - 4.0 / 29.0)
                };
                white[i] * relative * exposure
            });
            luminance.push(oklab.from_work(mat_vec(&to_work, xyz))[0] as f32);
            *pixel = xyz_to_lab(xyz, white);
            redness.push(pixel[1] as f32);
        }
        Self {
            lab,
            luminance,
            redness,
            skin: support.iter().map(|s| (255.0 * s).round() as u8).collect(),
            owner: support
                .iter()
                .map(|&s| if s > 0.0 { 0 } else { 255 })
                .collect(),
            clear: vec![0; support.len()],
        }
    }

    fn face(&self) -> BlemishFace<'_> {
        BlemishFace {
            face_id: FACE_ID,
            face_width: FACE_WIDTH,
            owner_index: 0,
            origin: ORIGIN,
            size: SIZE,
            frame_size: FRAME,
            luminance: &self.luminance,
            redness: &self.redness,
            face_skin: &self.skin,
            face_owner: &self.owner,
            protect: &self.clear,
            under_eye_l: &self.clear,
            under_eye_r: &self.clear,
            hair: None,
        }
    }
}

fn distance(proposal: &BlemishProposal, center: [u32; 2]) -> f64 {
    let [x, y] = std::array::from_fn(|i| {
        f64::from([proposal.x, proposal.y][i]) * f64::from(FRAME[i])
            - f64::from(ORIGIN[i] + center[i])
            - 0.5
    });
    x.hypot(y)
}

// TC-UNIT-BLM-003
#[test]
fn classifies_syn_blem_across_exposures_and_skin_tones() {
    let labels = labels();
    for tone in SKIN_TONES {
        let mut baseline = None;
        for exposure in [1.0, 0.5, 2.0] {
            let scene = Scene::new(&labels, tone, exposure);
            let face = scene.face();
            let candidates = detect(&[face], 50).unwrap();
            let proposals = classify(
                face,
                &scene.lab,
                &candidates,
                &ClassificationOptions::default(),
            )
            .unwrap();
            let mut correct = 0;
            let mut kinds = Vec::new();
            for label in &labels {
                let proposal = proposals
                    .iter()
                    .filter(|p| distance(p, label.center) <= 3.0)
                    .min_by(|a, b| distance(a, label.center).total_cmp(&distance(b, label.center)));
                let kind = proposal.map(|p| p.kind);
                kinds.push(kind);
                correct += usize::from(kind == Some(label.kind));
                if label.kind == FreckleField {
                    let field = proposal.expect("classified freckle");
                    assert_eq!(field.kind, FreckleField);
                    assert!(field.keep_default && !field.selected);
                    assert!(field.score.abs() < f32::EPSILON);
                }
            }
            assert!(
                correct * 100 >= labels.len() * 95,
                "{tone:?}, {exposure}: {kinds:?}"
            );
            if let Some(expected) = &baseline {
                assert_eq!(&kinds, expected, "{tone:?}, {exposure}");
            } else {
                baseline = Some(kinds);
            }
        }
    }
}

fn candidate(label: Label, radius: f32, roundness: f32, contrast: f32) -> BlemishCandidate {
    let [x, y] = std::array::from_fn(|i| {
        (f64::from(ORIGIN[i] + label.center[i]) + 0.5) / f64::from(FRAME[i])
    });
    BlemishCandidate {
        face_id: FACE_ID,
        x: x as f32,
        y: y as f32,
        r: radius,
        contrast,
        roundness,
        channel: Channel::Dark,
    }
}

// TC-UNIT-BLM-003
#[test]
fn freckle_field_requires_more_than_eight_uniform_small_dark_candidates() {
    let freckles: Vec<_> = (0..3)
        .flat_map(|y| (0..3).map(move |x| freckle(230 + 8 * x, 180 + 8 * y)))
        .collect();
    let points: Vec<_> = freckles
        .iter()
        .map(|&label| candidate(label, 0.008, 0.9, 4.0))
        .collect();
    let options = ClassificationOptions {
        auto_kinds: &[Acne, DarkSpot, FreckleField],
        fairness_passed: true,
        keep_freckles: false,
        ..ClassificationOptions::default()
    };
    let scene = Scene::new(&freckles, SKIN_TONES[1], 1.0);
    let classify_scene = |scene: &Scene, points: &[BlemishCandidate]| {
        classify(scene.face(), &scene.lab, points, &options).unwrap()
    };
    let proposals = classify_scene(&scene, &points);
    assert_eq!(proposals.len(), 9);
    assert!(
        proposals
            .iter()
            .all(|p| p.kind == FreckleField && !p.keep_default && !p.selected)
    );

    let mut large = points.clone();
    large[0].r = 0.009;
    let mut other_face = points.clone();
    other_face[0].face_id = FaceId(43);
    for points in [&points[..8], &large, &other_face] {
        assert!(
            classify_scene(&scene, points)
                .iter()
                .all(|p| p.kind != FreckleField)
        );
    }

    let mut varied = freckles;
    varied[0].delta[1] = 20.0;
    let scene = Scene::new(&varied, SKIN_TONES[1], 1.0);
    assert!(
        classify_scene(&scene, &points)
            .iter()
            .all(|p| p.kind != FreckleField)
    );
}

// TC-UNIT-BLM-003
#[test]
fn applies_kind_priority_score_selection_and_final_kind_ids() {
    let labels = &labels()[..4];
    let scene = Scene::new(labels, SKIN_TONES[1], 1.0);
    let candidates = [
        candidate(labels[0], 0.009, 0.9, 2.2),
        candidate(labels[1], 0.009, 0.9, 3.2),
        candidate(labels[2], 0.014, 0.9, 4.0),
        candidate(labels[3], 0.009, 0.4, 4.0),
    ];
    let options = ClassificationOptions {
        keep_moles: false,
        auto_kinds: &[Acne, DarkSpot, Mole, Scar],
        fairness_passed: true,
        ..ClassificationOptions::default()
    };
    let proposals = classify(scene.face(), &scene.lab, &candidates, &options).unwrap();
    assert_eq!(proposals.len(), 4);
    for (p, label) in proposals.iter().zip(labels) {
        assert_eq!(p.kind, label.kind);
        assert_eq!(p.id, spot_id("000000000000002a", p.x, p.y, label.kind));
    }
    assert!((proposals[0].score - 0.5).abs() <= 1e-6);
    assert!((proposals[1].score - 0.9 / (1.0 + (-1.5_f32).exp())).abs() <= 1e-6);
    assert!(proposals[..2].iter().all(|p| p.selected && !p.keep_default));
    assert!(
        proposals[2..]
            .iter()
            .all(|p| !p.selected && p.score.abs() < f32::EPSILON)
    );
    assert!(!proposals[2].keep_default);

    let proposals = classify(
        scene.face(),
        &scene.lab,
        &candidates,
        &ClassificationOptions::default(),
    )
    .unwrap();
    assert!(proposals.iter().all(|p| !p.selected));
    assert!(proposals[2].keep_default);
}

// TC-UNIT-BLM-003
#[test]
fn bright_round_candidate_requires_a_texture_change_to_be_a_scar() {
    let label = Label {
        center: [250, 210],
        kind: Scar,
        sigma: [3.2; 2],
        delta: [12.0, 0.0, 0.0],
    };
    let scene = Scene::new(&[label], SKIN_TONES[1], 1.0);
    let point = candidate(label, 0.009, 0.9, 4.0);
    let options = ClassificationOptions::default();
    let proposals = classify(scene.face(), &scene.lab, &[point], &options).unwrap();
    assert_eq!(proposals.len(), 1);
    assert_eq!(proposals[0].kind, Scar);

    let flat = vec![0.625; scene.luminance.len()];
    let flat_texture = BlemishFace {
        luminance: &flat,
        ..scene.face()
    };
    assert!(
        classify(flat_texture, &scene.lab, &[point], &options)
            .unwrap()
            .is_empty()
    );
}
