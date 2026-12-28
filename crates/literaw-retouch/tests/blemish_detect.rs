#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]

#[path = "../../literaw-testkit/tests/fixtures/syn_blem/scene.rs"]
mod syn_blem;

use literaw_ai::{face::FaceId, parsing::smoothstep};
use literaw_retouch::{
    blemish::detect::{BlemishCandidate, BlemishFace, Channel, detect},
    skin::gauss::normalized_gaussian,
};
use syn_blem::{Region, Scene, Spot};

fn face(scene: &Scene) -> BlemishFace<'_> {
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

fn distance(candidate: &BlemishCandidate, input: BlemishFace<'_>, spot: &Spot) -> f32 {
    let x = candidate.x * input.frame_size[0] as f32 - input.origin[0] as f32 - 0.5;
    let y = candidate.y * input.frame_size[1] as f32 - input.origin[1] as f32 - 0.5;
    (x - spot.x as f32).hypot(y - spot.y as f32)
}

fn median(values: &mut [f32]) -> f32 {
    values.sort_by(f32::total_cmp);
    f32::midpoint(values[(values.len() - 1) / 2], values[values.len() / 2])
}

// Reference contrast at the labeled center and radius, independent of the detector's extrema.
fn reference_contrast(
    scene: &Scene,
    input: BlemishFace<'_>,
    spot: &Spot,
    noise: &[Vec<f32>; 2],
) -> f32 {
    let (channel, plane, mad_factor) = if spot.red {
        (1, input.redness, 1.0)
    } else {
        (0, input.luminance, 1.4826)
    };
    let r = std::f32::consts::SQRT_2 * spot.sigma;
    let mut disk = Vec::new();
    let mut ring = Vec::new();
    let mut deviations = Vec::new();
    let bound = (2.5 * r).ceil() as usize;
    for y in spot.y - bound..=spot.y + bound {
        for x in spot.x - bound..=spot.x + bound {
            let d = (x.abs_diff(spot.x) as f32).hypot(y.abs_diff(spot.y) as f32);
            let p = y * scene.size as usize + x;
            if d <= r {
                disk.push(plane[p]);
            } else if (1.5 * r..=2.5 * r).contains(&d) {
                ring.push(plane[p]);
                if scene.face_skin[p] >= 128 && scene.face_owner[p] == 0 {
                    deviations.push(noise[channel][p]);
                }
            }
        }
    }
    let mean = |values: &[f32]| values.iter().sum::<f32>() / values.len() as f32;
    let center = median(&mut deviations);
    for value in &mut deviations {
        *value = (*value - center).abs();
    }
    (mean(&disk) - mean(&ring)).abs() / (mad_factor * median(&mut deviations))
}

// TC-UNIT-BLM-001
#[test]
fn recalls_all_eligible_syn_blem_spots_and_respects_exclusions() {
    let scene = Scene::new(640, 560.0);
    let input = face(&scene);
    let support: Vec<_> = scene
        .face_skin
        .iter()
        .zip(&scene.face_owner)
        .map(|(&skin, &owner)| {
            if owner == 0 {
                smoothstep(0.3, 0.7, f32::from(skin) / 255.0)
            } else {
                0.0
            }
        })
        .collect();
    let noise = [input.luminance, input.redness].map(|plane| {
        plane
            .iter()
            .zip(normalized_gaussian(
                plane,
                &support,
                scene.size,
                scene.size,
                0.016 * scene.face_width,
            ))
            .map(|(&value, blur)| value - blur)
            .collect()
    });

    let candidates = detect(&[input], 50).unwrap();
    assert!(
        candidates
            .iter()
            .any(|point| point.channel == Channel::Dark)
    );
    assert!(candidates.iter().any(|point| point.channel == Channel::Red));
    let mut recalled = 0;
    for spot in &scene.spots {
        let matches = candidates
            .iter()
            .filter(|c| {
                distance(c, input, spot)
                    <= (std::f32::consts::SQRT_2 * spot.sigma).max(0.005 * scene.face_width)
            })
            .count();
        if spot.region == Region::Skin {
            assert!(
                reference_contrast(&scene, input, spot, &noise) >= 2.6,
                "weak fixture label at {},{}",
                spot.x,
                spot.y
            );
            assert_eq!(matches, 1, "spot at {},{}", spot.x, spot.y);
            recalled += 1;
        } else {
            assert_eq!(matches, 0, "excluded spot at {},{}", spot.x, spot.y);
        }
    }
    assert_eq!(recalled, 25);
    for point in &candidates {
        let x = (point.x * input.frame_size[0] as f32).floor() as usize - input.origin[0] as usize;
        let y = (point.y * input.frame_size[1] as f32).floor() as usize - input.origin[1] as usize;
        let p = y * scene.size as usize + x;
        assert_eq!(point.face_id, input.face_id);
        assert!(scene.face_skin[p] >= 128 && scene.face_owner[p] == 0);
        assert_eq!(
            (scene.protect[p], scene.under_eye_l[p], scene.under_eye_r[p]),
            (0, 0, 0)
        );
        assert!(scene.hair[p] < 77);
        assert!(point.contrast >= 2.2);
        assert!((0.004..=0.03).contains(&point.r));
        assert!(point.roundness >= 0.35);
        assert!(
            (point.x * input.frame_size[0] as f32 - (x as f32 + input.origin[0] as f32 + 0.5))
                .abs()
                < 1e-4
        );
        assert!(
            (point.y * input.frame_size[1] as f32 - (y as f32 + input.origin[1] as f32 + 0.5))
                .abs()
                < 1e-4
        );
    }
    assert!(candidates.windows(2).all(|p| {
        p[1].contrast
            .total_cmp(&p[0].contrast)
            .then_with(|| p[0].y.total_cmp(&p[1].y))
            .then_with(|| p[0].x.total_cmp(&p[1].x))
            .is_le()
    }));
    assert!(candidates == detect(&[input], 50).unwrap());
}

// TC-UNIT-BLM-001
#[test]
fn reduced_detects_hair_region_spots_when_hair_plane_is_missing() {
    let scene = Scene::new(640, 560.0);
    let input = BlemishFace {
        hair: None,
        ..face(&scene)
    };
    let candidates = detect(&[input], 50).unwrap();
    for spot in &scene.spots {
        let found = candidates
            .iter()
            .any(|c| distance(c, input, spot) <= 0.005 * scene.face_width);
        match spot.region {
            Region::Skin | Region::Hair => assert!(found, "spot at {},{}", spot.x, spot.y),
            _ => assert!(!found, "excluded spot at {},{}", spot.x, spot.y),
        }
    }
}

// TC-UNIT-BLM-001
#[test]
fn protect_is_dilated_and_disk_coverage_is_required() {
    let mut scene = Scene::new(640, 560.0);
    let (x, y) = (scene.spots[14].x, scene.spots[14].y);
    let w = scene.size as usize;
    let hits = |scene: &Scene| {
        let input = face(scene);
        let spot = &scene.spots[14];
        detect(&[input], 50)
            .unwrap()
            .iter()
            .any(|c| distance(c, input, spot) <= 2.0)
    };
    assert!(hits(&scene));

    // Outside the original protect pixels, inside the 0.01 W_f dilation.
    scene.protect[y * w + x + 4] = 255;
    assert!(!hits(&scene));
    scene.protect[y * w + x + 4] = 0;

    // The center is skin, but the right portion of the disk is under the eye.
    for row in y - 20..=y + 20 {
        scene.under_eye_r[row * w + x + 3..=row * w + x + 20].fill(255);
    }
    assert!(!hits(&scene));
}
