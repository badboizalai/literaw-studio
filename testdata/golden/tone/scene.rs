//! Deterministic SYN-TONE input shared by the N15 golden tests and CPU benchmark.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::expect_used,
    clippy::type_complexity
)]

use std::{collections::BTreeMap, sync::Arc};

use literaw_color::oklab::OklabWork;
use literaw_core::{
    graph::{CacheKey, develop::FeatureAnalysis},
    mask::{
        coord::{CoordMap, RenderRegion},
        stroke::GuideSource,
    },
    nodes::retouch::{
        skin::{SkinError, SkinInputs},
        tone::{
            Affine2, Capability, Face, FaceId, FaceMasks, FaceQuality, Keypoints6, LANDMARK_COUNT,
            MaskClass, MaskPlane, MaskSet, MaskSource, Point3N, PointN, Pose, RectN, ToneInputs,
            face_regions,
        },
    },
    params::mask::MaskError,
};
use literaw_retouch::tone::{
    ApplyTo, SkinEvenParams, SkinRednessParams, SkinToneParams, ToneLayer, TonePreset,
};
use literaw_testkit::syn_tone::{SynTone, syn_tone};
use tokio_util::sync::CancellationToken;

const CHIN: usize = 152;

struct Grid {
    w: u32,
    h: u32,
}

impl CoordMap for Grid {
    fn s_to_o(&self, level: u8, [x, y]: [f32; 2]) -> [f32; 2] {
        let s = 2f32.powi(level.into());
        [x * s / self.w as f32, y * s / self.h as f32]
    }
    fn o_pixel_size(&self) -> [u32; 2] {
        [self.w, self.h]
    }
    fn o_to_s_l0(&self, [u, v]: [f32; 2]) -> Option<[f64; 2]> {
        Some([f64::from(u * self.w as f32), f64::from(v * self.h as f32)])
    }
}

impl GuideSource for Grid {
    fn oklab(&self, _: RenderRegion) -> Result<Vec<[f32; 3]>, MaskError> {
        panic!("polygon masks need no guide");
    }
}

fn syn_face(t: &SynTone, [w, h]: [u32; 2]) -> Face {
    let (cx, cy) = (0.8 * t.face_w, 0.75 * t.face_w);
    let (fw, fh) = (w as f32, h as f32);
    let at = |u: f32, v: f32| Point3N {
        x: (cx + u * t.face_w) / fw,
        y: (cy + v * t.face_w) / fh,
        z: 0.0,
    };
    let mut points = Box::new([at(0.0, 0.0); LANDMARK_COUNT]);
    points[usize::from(face_regions::CHEEK_LEFT)] = at(0.33, 0.28);
    points[usize::from(face_regions::CHEEK_RIGHT)] = at(-0.33, 0.28);
    points[usize::from(face_regions::EYE_CORNER_OUTER_LEFT)] = at(0.15, -0.08);
    points[usize::from(face_regions::EYE_CORNER_OUTER_RIGHT)] = at(-0.15, -0.08);
    points[CHIN] = at(0.0, 0.65);
    let ring = [[-0.08, -0.05], [0.08, -0.05], [0.08, 0.05], [-0.08, 0.05]];
    for (patch, [u, v]) in [
        (face_regions::SKIN_PATCH_LEFT, [0.24, 0.10]),
        (face_regions::SKIN_PATCH_RIGHT, [-0.24, 0.10]),
        (face_regions::SKIN_PATCH_FOREHEAD, [0.0, -0.38]),
    ] {
        for (&idx, [du, dv]) in patch.iter().zip(ring) {
            points[usize::from(idx)] = at(u + du, v + dv);
        }
    }
    let oval_len = face_regions::FACE_OVAL.len() as f32;
    for (k, &idx) in face_regions::FACE_OVAL.iter().enumerate() {
        let theta = std::f32::consts::TAU * k as f32 / oval_len;
        points[usize::from(idx)] = at(0.50 * theta.cos(), 0.65 * theta.sin());
    }
    Face {
        face_id: FaceId(7),
        bbox: RectN {
            x: (cx - 0.5 * t.face_w) / fw,
            y: (cy - 0.65 * t.face_w) / fh,
            w: t.face_w / fw,
            h: t.face_h / fh,
        },
        score: 1.0,
        presence: Some(1.0),
        keypoints: Keypoints6([PointN { x: 0.0, y: 0.0 }; 6]),
        landmarks: Some(points),
        iod_px: 0.45 * t.face_w,
        face_w_px: t.face_w,
        face_h_px: t.face_h,
        pose: Pose {
            yaw_deg: 0.0,
            pitch_deg: 0.0,
            roll_deg: 0.0,
        },
        quality: FaceQuality::default(),
        roi_passes: 1,
    }
}

fn syn_analysis(t: &SynTone, face: &Face, [fw, fh]: [u32; 2]) -> FeatureAnalysis {
    let (w, h) = (t.width, t.height);
    let plane = |alpha: &[f32]| {
        let data: Vec<u8> = alpha
            .iter()
            .map(|&a| (a.clamp(0.0, 1.0) * 255.0).round() as u8)
            .collect();
        MaskPlane::new(
            w,
            h,
            Affine2 {
                m: [[1.0 / fw as f32, 0.0, 0.0], [0.0, 1.0 / fh as f32, 0.0]],
            },
            data.into(),
            1.0,
            MaskSource::Polygon,
        )
    };
    let owner: Vec<f32> = t
        .face
        .iter()
        .map(|&a| if a > 0.0 { 0.0 } else { 1.0 })
        .collect();
    let mut key = [0u8; 32];
    key[..8].copy_from_slice(&t.fnv1a().to_le_bytes());
    FeatureAnalysis {
        key,
        source_size_l0: [fw, fh],
        coords: Arc::new(Grid { w: fw, h: fh }),
        guide: Arc::new(Grid { w: fw, h: fh }),
        masks: Arc::new(MaskSet {
            capability: Capability::Reduced,
            faceset_hash: [0; 32],
            mask_w: w,
            mask_h: h,
            global: BTreeMap::from([(MaskClass::BodySkin, plane(&t.body))]),
            faces: vec![FaceMasks {
                face_id: face.face_id,
                planes: BTreeMap::from([
                    (MaskClass::FaceSkin, plane(&t.face)),
                    (MaskClass::Neck, plane(&t.neck)),
                ]),
            }],
            face_owner: Some(plane(&owner)),
            models: Vec::new(),
            impl_version: 1,
        }),
        faces: Vec::new(),
    }
}

pub struct Scene {
    pub t: SynTone,
    pub face: Face,
    analysis: FeatureAnalysis,
    pub input: Vec<[f32; 3]>,
    grid: Grid,
}

impl Scene {
    pub fn in_frame(group: usize, face_w: u32, seed: u64, frame: Option<[u32; 2]>) -> Self {
        let ok = OklabWork::new().expect("working colour space");
        let t = syn_tone(group, face_w, seed);
        let input = t
            .lab
            .iter()
            .map(|p| ok.to_work(p.map(f64::from)).map(|c| c as f32))
            .collect();
        let [w, h] = frame.unwrap_or([t.width, t.height]);
        assert!(t.width <= w && t.height <= h);
        let face = syn_face(&t, [w, h]);
        let analysis = syn_analysis(&t, &face, [w, h]);
        Self {
            t,
            face,
            analysis,
            input,
            grid: Grid { w, h },
        }
    }

    pub fn read(&self, region: RenderRegion) -> Vec<[f32; 3]> {
        let [width, height] = [self.t.width, self.t.height];
        let mut out = Vec::with_capacity((region.w * region.h) as usize);
        for y in region.y..region.y + region.h {
            for x in region.x..region.x + region.w {
                let (x, y) = (x << region.level, y << region.level);
                out.push(if x < width && y < height {
                    self.input[(y * width + x) as usize]
                } else {
                    self.input[0]
                });
            }
        }
        out
    }

    pub fn inputs<'a>(
        &'a self,
        read_rgb: &'a (dyn Fn(RenderRegion) -> Result<Vec<[f32; 3]>, SkinError> + Sync + 'a),
        cancel: &'a CancellationToken,
    ) -> ToneInputs<'a> {
        ToneInputs::from_n15(SkinInputs {
            frame: [self.grid.w, self.grid.h],
            input_key: CacheKey(self.analysis.key),
            analysis: Some(&self.analysis),
            coords: &self.grid,
            read_rgb,
            cancel,
        })
    }
}

pub fn even(amount: u8, body_match: u8) -> ToneLayer {
    ToneLayer::Even(SkinEvenParams {
        amount,
        keep_flush: 40,
        body_match,
    })
}

pub fn redness(amount: u8) -> ToneLayer {
    ToneLayer::Redness(SkinRednessParams {
        amount,
        keep_flush: 40,
    })
}

pub fn tone(preset: TonePreset, amount: u8) -> ToneLayer {
    ToneLayer::Tone(SkinToneParams {
        preset,
        amount,
        apply_to: ApplyTo::AllSkin,
    })
}
