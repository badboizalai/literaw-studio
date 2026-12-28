//! SYN-SKIN with 40 labeled Gaussian spots for SPEC-R02.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]

#[path = "../syn_skin/bands.rs"]
mod syn_skin;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Region {
    Skin,
    Protect,
    Hair,
    UnderEyeLeft,
    UnderEyeRight,
    OtherFace,
}

pub struct Spot {
    pub x: usize,
    pub y: usize,
    pub sigma: f32,
    pub red: bool,
    pub region: Region,
}

pub struct Scene {
    pub size: u32,
    pub face_width: f32,
    pub luminance: Vec<f32>,
    pub redness: Vec<f32>,
    pub face_skin: Vec<u8>,
    pub face_owner: Vec<u8>,
    pub protect: Vec<u8>,
    pub hair: Vec<u8>,
    pub under_eye_l: Vec<u8>,
    pub under_eye_r: Vec<u8>,
    pub spots: Vec<Spot>,
}

impl Scene {
    pub fn new(size: u32, face_width: f32) -> Self {
        let (luminance, support) = syn_skin::sample(size, size, face_width, 2026);
        let mut scene = Self {
            size,
            face_width,
            redness: luminance.iter().map(|&l| 10.0 + 3.0 * l).collect(),
            face_skin: support.iter().map(|&s| (255.0 * s).round() as u8).collect(),
            face_owner: support
                .iter()
                .map(|&s| if s > 0.0 { 0 } else { 255 })
                .collect(),
            protect: vec![0; support.len()],
            hair: vec![0; support.len()],
            under_eye_l: vec![0; support.len()],
            under_eye_r: vec![0; support.len()],
            luminance,
            spots: Vec::with_capacity(40),
        };
        let center = (size / 2) as f32;
        for row in 0..5 {
            for col in 0..8 {
                let i = row * 8 + col;
                let spot = Spot {
                    x: (center + (col as f32 - 3.5) * 0.087 * face_width).round() as usize,
                    y: (center + (row as f32 - 2.0) * 0.14 * face_width).round() as usize,
                    sigma: [0.003, 0.005, 0.008, 0.012, 0.018][i % 5] * face_width,
                    red: i % 2 == 0,
                    region: match i {
                        0..=9 => Region::Protect,
                        12 | 13 => Region::Hair,
                        18 => Region::UnderEyeLeft,
                        21 => Region::UnderEyeRight,
                        27 => Region::OtherFace,
                        _ => Region::Skin,
                    },
                };
                let w = size as usize;
                let radius = (0.038 * face_width).ceil() as usize;
                let extent = (4.0 * spot.sigma).ceil() as usize;
                let bound = extent.max(radius);
                for y in spot.y.saturating_sub(bound)..=(spot.y + bound).min(w - 1) {
                    for x in spot.x.saturating_sub(bound)..=(spot.x + bound).min(w - 1) {
                        let d2 = (x.abs_diff(spot.x).pow(2) + y.abs_diff(spot.y).pow(2)) as f32;
                        let g = (-0.5 * d2 / spot.sigma.powi(2)).exp();
                        let p = y * w + x;
                        if spot.red {
                            scene.redness[p] += 8.0 * g;
                            // A subset responds in both channels and must be merged.
                            if i % 4 == 0 {
                                scene.luminance[p] -= 0.10 * g;
                            }
                        } else {
                            scene.luminance[p] -= 0.12 * g;
                        }
                        if d2 <= (radius * radius) as f32 {
                            match spot.region {
                                Region::Protect => scene.protect[p] = 255,
                                Region::Hair => scene.hair[p] = 90,
                                Region::UnderEyeLeft => scene.under_eye_l[p] = 255,
                                Region::UnderEyeRight => scene.under_eye_r[p] = 255,
                                Region::OtherFace => scene.face_owner[p] = 1,
                                Region::Skin => {}
                            }
                        }
                    }
                }
                scene.spots.push(spot);
            }
        }
        scene
    }
}
