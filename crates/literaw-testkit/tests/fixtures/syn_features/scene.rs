//! Seeded SYN-EYE/TEETH/LIP patterns (SPEC-R04 contract §8).
#![allow(
    clippy::approx_constant, // 0.318 is an ellipse radius, not 1/pi
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::many_single_char_names,
    clippy::too_many_lines,
    clippy::unwrap_used
)]

use literaw_ai::parsing::signed_distance_polygon;
use literaw_color::{
    cat::bradford_xy,
    oklab::OklabWork,
    primaries::{D50_XY, D65_XY, Mat3, REC2020, mat_mul, mat_vec},
};
use literaw_retouch::features::FeatureMasks;

pub struct Scene {
    pub size: [u32; 2],
    pub iod: f32,
    pub oklab: Vec<[f32; 3]>,
    pub sclera: Vec<f32>,
    pub iris: Vec<f32>,
    pub teeth: Vec<f32>,
    pub lips: Vec<f32>,
    pub lips_outer: Vec<[f32; 2]>,
    pub vessel: Vec<[u32; 2]>,
    pub background: Vec<[u32; 2]>,
    eye: Vec<f32>,
    mouth_inner: Vec<f32>,
}

impl Scene {
    pub fn new(size: [u32; 2], iod: f32, seed: u32, case: usize, iso6400: bool) -> Self {
        let [w, h] = size;
        let n = w as usize * h as usize;
        let mouth = [w as f32 * 0.5, h as f32 * 0.64];
        let at_mouth = |[x, y]: [f32; 2]| [mouth[0] + x * iod, mouth[1] + y * iod];
        let lips_outer = [
            [-0.37, 0.0],
            [-0.21, -0.066],
            [-0.081, -0.11],
            [0.0, -0.087],
            [0.081, -0.11],
            [0.21, -0.066],
            [0.37, 0.0],
            [0.21, 0.103],
            [0.0, 0.13],
            [-0.21, 0.103],
        ]
        .map(at_mouth)
        .to_vec();
        let mut scene = Self {
            size,
            iod,
            oklab: Vec::with_capacity(n),
            sclera: vec![0.0; n],
            iris: vec![0.0; n],
            teeth: vec![0.0; n],
            lips: vec![0.0; n],
            eye: vec![0.0; n],
            mouth_inner: vec![0.0; n],
            lips_outer,
            vessel: Vec::new(),
            background: Vec::new(),
        };
        let oklab = OklabWork::new().unwrap();
        let xyz_to_work = mat_mul(
            &REC2020.xyz_to_rgb().unwrap(),
            &bradford_xy(D50_XY, D65_XY).unwrap(),
        );
        let white = D50_XY.to_xyz().unwrap();
        let mut rng = seed;
        let variant = case % 3;
        let teeth_count = [6.0, 7.0, 8.0][variant];
        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) as usize;
                let point = [x as f32 + 0.5, y as f32 + 0.5];
                let u = (point[0] - w as f32 * 0.5).abs() / iod - 0.5;
                let v = (point[1] - h as f32 * 0.27) / iod;
                let mx = (point[0] - mouth[0]) / iod;
                let my = (point[1] - mouth[1]) / iod;
                let mut lab = [54.0, 10.0, 14.0];
                if ellipse(u, v, 0.31, 0.126) {
                    scene.eye[i] = 1.0;
                    if ellipse(u, v, 0.103, 0.103) {
                        scene.iris[i] = 1.0;
                        lab = [[30.0, 13.0, 22.0], [47.0, -5.0, -16.0], [13.0, 4.0, 5.0]][variant];
                        if ellipse(u, v, 0.03, 0.03) {
                            lab = [8.5, 0.0, 0.0];
                        }
                        if ellipse(u + 0.031, v + 0.051, 0.016, 0.016) {
                            lab = [98.0, 0.0, 0.0];
                        }
                    } else {
                        scene.sclera[i] = 1.0;
                        let chroma = [4.0, 8.0, 12.0][variant];
                        lab = [[60.0, 75.0, 88.0][variant], 0.8 * chroma, 0.6 * chroma];
                        lab[1] += (random(&mut rng) - 0.5) * 0.35;
                        // Cubic Bézier: equispaced x control points, curved y.
                        let t = f64::from((u + 0.274) / 0.154);
                        if (0.0..=1.0).contains(&t) {
                            let y_curve = 0.045 * (1.0 - t).powi(3) - 0.105 * t * (1.0 - t).powi(2)
                                + 0.16 * t.powi(2) * (1.0 - t)
                                - 0.002 * t.powi(3);
                            let distance = (f64::from(v) - y_curve).abs();
                            if distance < 0.005 {
                                lab[1] += 8.0;
                            }
                            if (0.1..0.9).contains(&t) && distance < 0.003 {
                                scene.vessel.push([x, y]);
                            }
                            if distance > 0.043 && u < -0.16 && v > 0.055 {
                                scene.background.push([x, y]);
                            }
                        }
                    }
                } else if ellipse(mx, my - 0.006, 0.318, 0.054) {
                    scene.mouth_inner[i] = 1.0;
                    lab = [24.0, 29.0, 11.0];
                    let slot = (f64::from(mx) + 0.31) * teeth_count / 0.62;
                    let tx = (slot.fract() - 0.5) * 2.0;
                    if tx.powi(6) + (f64::from(my - 0.001) / 0.039).powi(6) < 1.0 {
                        scene.teeth[i] = 1.0;
                        lab = [[70.0, 80.0, 88.0][variant], 2.0, [8.0, 15.0, 25.0][variant]];
                        if case == 3 {
                            lab[2] = -1.0;
                        }
                    }
                } else if mx.abs() < 0.37
                    && (-0.11..0.13).contains(&my)
                    && signed_distance_polygon(&scene.lips_outer, point) <= 0.0
                {
                    scene.lips[i] = 1.0;
                    lab = [[44.0, 37.0, 19.0], [56.0, 34.0, 0.0], [37.0, 20.0, 16.0]][variant];
                    lab[0] += 13.0 * (-0.5 * (f64::from(my - 0.076) / 0.011).powi(2)).exp();
                }
                let mut rgb = lab_to_work(lab, white, &xyz_to_work);
                if iso6400 {
                    // Signal-dependent shot noise and a read floor, in linear working RGB.
                    // The synthetic model has about 18:1 SNR at 18% grey.
                    for value in &mut rgb {
                        let z = (0..12).map(|_| random(&mut rng)).sum::<f64>() - 6.0;
                        *value += z * (0.0005 * value.max(0.0) + 0.0025_f64.powi(2)).sqrt();
                    }
                }
                scene.oklab.push(oklab.from_work(rgb).map(|c| c as f32));
            }
        }
        scene
    }

    pub fn masks(&self) -> FeatureMasks<'_> {
        FeatureMasks {
            sclera: &self.sclera,
            iris: &self.iris,
            eye: &self.eye,
            teeth: &self.teeth,
            mouth_inner: &self.mouth_inner,
            lips: &self.lips,
        }
    }
}

fn ellipse(x: f32, y: f32, rx: f32, ry: f32) -> bool {
    (x / rx).powi(2) + (y / ry).powi(2) < 1.0
}

fn random(state: &mut u32) -> f64 {
    *state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    f64::from(*state) / (f64::from(u32::MAX) + 1.0)
}

fn lab_to_work([l, a, b]: [f64; 3], white: [f64; 3], xyz_to_work: &Mat3) -> [f64; 3] {
    let y = (l + 16.0) / 116.0;
    let xyz = [y + a / 500.0, y, y - b / 200.0];
    let xyz = std::array::from_fn(|i| {
        let f = xyz[i];
        white[i]
            * if f > 6.0 / 29.0 {
                f.powi(3)
            } else {
                (116.0 * f - 16.0) * 27.0 / 24389.0
            }
    });
    mat_vec(xyz_to_work, xyz)
}
