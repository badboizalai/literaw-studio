//! SPEC-M03 T-M03-06 — ROI xoay, landmark hai lượt, thước đo, `face_id`, cờ chất lượng
//! (TC-UNIT-FACE-004). Mặt tổng hợp dựng từ canonical face model của MediaPipe (Apache-2.0); không
//! có ảnh mặt người thật trong repo.
#![allow(clippy::unwrap_used)]
#![allow(clippy::many_single_char_names)] // tọa độ và hệ số affine
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)] // tọa độ pixel nhỏ, không âm

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use literaw_ai::{
    backend::OrtBackend,
    face::{
        Affine2, AnalysisImage, AnalysisSource, AnalysisSpace, BlazeFaceShort, Detection, Face,
        FaceError, FaceLandmarks478, Keypoints6, LANDMARK_COUNT, LandmarkModel, Landmarks478,
        Point3N, PointN, RectN, detect_multiscale, face_id_of, landmark_faces, regions as r,
        roi_from_detection, roi_from_landmarks,
    },
    provider::{HealthFile, ProviderPrefs, ProviderSelector},
    runtime::{
        AiError, BlocklistRule, InferenceBackend, LockEntry, ModelLock, Precision, Provider,
        ResolvedModel, Session, SessionStats, TensorOwned, TensorSpec, TensorView,
    },
    service::{Host, InferenceService, Priority, fallback::RuntimeChanged},
};
use literaw_core::{
    analysis::PyramidSource,
    geom::{CropRect, GeomMap, Orientation, frames::Homography},
    pyramid::{LinearImage, PreviewPyramid},
};
use proptest::prelude::*;
use sha2::{Digest, Sha256};
use tempfile::TempDir;
use tokio_util::sync::CancellationToken;

const OBJ: &str = include_str!("../../../tools/gen-landmark-regions/data/canonical_face_model.obj");
const LOCK: &[u8] = include_bytes!("../../../models/models.lock.json");
const SPACE: AnalysisSpace = space(6000, 4000);

const fn space(w: u32, h: u32) -> AnalysisSpace {
    AnalysisSpace {
        width_px_full: w,
        height_px_full: h,
        orientation: 1,
        lens_profile_hash: [0; 32],
    }
}

// ───────────── Mặt tổng hợp ─────────────

/// Canonical model (cm; x sang phải ảnh, y lên, z về phía máy ảnh) + 10 điểm mống mắt.
fn canonical() -> Vec<[f32; 3]> {
    let mut v: Vec<[f32; 3]> = OBJ
        .lines()
        .filter_map(|l| l.strip_prefix("v "))
        .map(|l| {
            let n: Vec<f32> = l.split_whitespace().map(|s| s.parse().unwrap()).collect();
            n.try_into().unwrap()
        })
        .collect();
    assert_eq!(v.len(), 468);
    // 468–472 mắt phải, 473–477 mắt trái.
    for eye in [r::EYE_RIGHT, r::EYE_LEFT] {
        let mean =
            |k: usize| eye.iter().map(|&i| v[usize::from(i)][k]).sum::<f32>() / eye.len() as f32;
        let centre = [mean(0), mean(1), mean(2)];
        v.extend([centre; 5]);
    }
    v
}

#[derive(Clone, Copy)]
struct Synth {
    /// px ảnh gốc
    at: [f32; 2],
    px_per_cm: f32,
    /// Độ; cùng quy ước dấu với `Pose`.
    roll: f32,
    yaw: f32,
    pitch: f32,
}

const FRONT: Synth = Synth {
    at: [3000.0, 2000.0],
    px_per_cm: 40.0,
    roll: 0.0,
    yaw: 0.0,
    pitch: 0.0,
};

impl Synth {
    /// Chiếu song song; quay pitch, rồi yaw, rồi roll (thứ tự của `Pose`).
    fn landmarks(&self, s: &AnalysisSpace) -> Landmarks478 {
        let [(sr, cr), (sy, cy), (sp, cp)] =
            [self.roll, self.yaw, self.pitch].map(|d| d.to_radians().sin_cos());
        let (w, h) = (s.width_px_full as f32, s.height_px_full as f32);
        let points: Vec<_> = canonical()
            .into_iter()
            .map(|[x, y, z]| {
                let (y, z) = (y * cp + z * sp, -y * sp + z * cp);
                let (x, z) = (x * cy - z * sy, x * sy + z * cy);
                let (x, y) = (x * cr - y * sr, x * sr + y * cr);
                Point3N {
                    x: (self.at[0] + self.px_per_cm * x) / w,
                    y: (self.at[1] - self.px_per_cm * y) / h,
                    z: -self.px_per_cm * z / w,
                }
            })
            .collect();
        points.try_into().ok().unwrap()
    }

    /// Phát hiện đúng: hộp bao landmark, keypoint mắt ở tâm mống mắt.
    fn detection(&self, s: &AnalysisSpace) -> Detection {
        let points = self.landmarks(s);
        let fold = |get: fn(&Point3N) -> f32, f: fn(f32, f32) -> f32| {
            points.iter().map(get).reduce(f).unwrap()
        };
        let (x, y) = (fold(|p| p.x, f32::min), fold(|p| p.y, f32::min));
        let mut keypoints = [PointN { x: 0.0, y: 0.0 }; 6];
        keypoints[0] = points[468].xy();
        keypoints[1] = points[473].xy();
        Detection {
            bbox: RectN {
                x,
                y,
                w: fold(|p| p.x, f32::max) - x,
                h: fold(|p| p.y, f32::max) - y,
            },
            score: 0.9,
            keypoints: Keypoints6(keypoints),
        }
    }
}

/// Vừa là nguồn ảnh vừa là model: nhớ affine của crop vừa lấy, rồi trả landmark thật của mặt gần
/// tâm crop nhất qua phép nghịch đảo của nó.
struct Stage {
    space: AnalysisSpace,
    faces: Vec<Landmarks478>,
    presence: fn(usize) -> f32,
    crops: Mutex<Vec<Affine2>>,
}

impl Stage {
    fn new(space: AnalysisSpace, faces: &[Synth]) -> Self {
        Self {
            space,
            faces: faces.iter().map(|f| f.landmarks(&space)).collect(),
            presence: |_| 0.9,
            crops: Mutex::default(),
        }
    }

    fn image(&self, grey: u8, exposure_gain: f32) -> AnalysisImage {
        AnalysisImage {
            w: 300,
            h: 200,
            rgb8: vec![grey; 300 * 200 * 3],
            space: self.space,
            exposure_gain,
            ctx_hash: [0; 32],
        }
    }

    fn run(&self, dets: Vec<Detection>, max: usize) -> (Vec<Face>, u32) {
        let cancel = CancellationToken::new();
        landmark_faces(self, &self.image(128, 1.0), self, dets, max, &cancel).unwrap()
    }
}

impl AnalysisSource for Stage {
    fn analysis_image(&self, _: u32, _: &CancellationToken) -> Result<AnalysisImage, FaceError> {
        Err(FaceError::Source("not needed".into()))
    }
    fn sample_affine(
        &self,
        m: &Affine2,
        w: u32,
        h: u32,
        cancel: &CancellationToken,
    ) -> Result<Vec<u8>, FaceError> {
        if cancel.is_cancelled() {
            return Err(FaceError::Cancelled);
        }
        self.crops.lock().unwrap().push(*m);
        Ok(vec![0; (w * h * 3) as usize])
    }
}

/// Nghịch đảo của `m` tại `p`.
fn invert(m: &Affine2, p: PointN) -> [f32; 2] {
    let [[a, b, tx], [c, d, ty]] = m.m.map(|r| r.map(f64::from));
    let (x, y) = (f64::from(p.x) - tx, f64::from(p.y) - ty);
    let det = a * d - b * c;
    [
        ((d * x - b * y) / det) as f32,
        ((a * y - c * x) / det) as f32,
    ]
}

impl LandmarkModel for Stage {
    fn model_id(&self) -> &'static str {
        "fake"
    }
    fn input_size(&self) -> u32 {
        256
    }
    fn landmarks(
        &self,
        crop: &[u8],
        _: &CancellationToken,
    ) -> Result<(Landmarks478, f32), FaceError> {
        assert_eq!(crop.len(), 256 * 256 * 3);
        let m = *self.crops.lock().unwrap().last().unwrap();
        let off = |f: &Landmarks478| {
            let [x, y] = invert(&m, f[4].xy());
            (x - 128.0).hypot(y - 128.0)
        };
        let near = |a: &usize, b: &usize| off(&self.faces[*a]).total_cmp(&off(&self.faces[*b]));
        let i = (0..self.faces.len()).min_by(near).unwrap();
        // Px crop trên mỗi đơn vị x chuẩn hóa.
        let scale = 1.0
            / m.m[0][0].hypot(
                m.m[1][0] * self.space.height_px_full as f32 / self.space.width_px_full as f32,
            );
        let mut points = self.faces[i].clone();
        for p in points.iter_mut() {
            let [x, y] = invert(&m, p.xy());
            *p = Point3N {
                x,
                y,
                z: p.z * scale,
            };
        }
        Ok((points, (self.presence)(i)))
    }
}

/// Lệch lớn nhất, px ảnh gốc (cả z).
fn max_error_px(a: &Landmarks478, b: &Landmarks478, s: &AnalysisSpace) -> f32 {
    let (w, h) = (s.width_px_full as f32, s.height_px_full as f32);
    let d = a.iter().zip(b.iter());
    d.map(|(a, b)| {
        let dx = ((a.x - b.x) * w).hypot((a.y - b.y) * h);
        dx.max((a.z - b.z).abs() * w)
    })
    .fold(0.0, f32::max)
}

fn analyze(face: Synth) -> Face {
    let stage = Stage::new(SPACE, &[face]);
    let (mut faces, rejected) = stage.run(vec![face.detection(&SPACE)], 16);
    assert_eq!((faces.len(), rejected), (1, 0));
    faces.remove(0)
}

// ───────────── ROI ─────────────

proptest! {
    // TC-UNIT-FACE-004: affine của ROI khớp phép chiếu ngược viết độc lập; đường mắt nằm ngang
    // trong crop, mắt phải của chủ thể ở bên trái.
    #[test]
    fn roi_affine_round_trip(
        w in 500_u32..12_000, h in 500_u32..12_000,
        cx in 0.05_f64..0.95, cy in 0.05_f64..0.95,
        bw in 20.0_f64..3000.0, bh in 20.0_f64..3000.0,
        deg in -180.0_f64..180.0,
        u in 0.0_f64..256.0, v in 0.0_f64..256.0,
    ) {
        let s = space(w, h);
        let (fw, fh) = (f64::from(w), f64::from(h));
        let (sin, cos) = deg.to_radians().sin_cos();
        let (px, py) = (cx * fw, cy * fh);
        // Mắt phải → mắt trái quay `deg` thuận chiều kim đồng hồ trên ảnh.
        let eye = |k: f64| PointN {
            x: ((px + k * bw * cos) / fw) as f32,
            y: ((py + k * bw * sin) / fh) as f32,
        };
        let mut keypoints = [eye(0.0); 6];
        keypoints[0] = eye(-0.2);
        keypoints[1] = eye(0.2);
        let d = Detection {
            bbox: RectN {
                x: ((px - bw / 2.0) / fw) as f32,
                y: ((py - bh / 2.0) / fh) as f32,
                w: (bw / fw) as f32,
                h: (bh / fh) as f32,
            },
            score: 1.0,
            keypoints: Keypoints6(keypoints),
        };
        let roi = roi_from_detection(&d, &s);
        let side = 1.5 * bw.max(bh);
        prop_assert!((f64::from(roi.side) - side).abs() <= 1e-3 * side);
        let m = roi.crop_to_analysis(256, &s);

        let k = side / 256.0;
        let (du, dv) = ((u - 128.0) * k, (v - 128.0) * k);
        let want = [(px + du * cos - dv * sin) / fw, (py + du * sin + dv * cos) / fh];
        let got = m.apply(PointN { x: u as f32, y: v as f32 });
        prop_assert!((f64::from(got.x) - want[0]).abs() <= 1e-4);
        prop_assert!((f64::from(got.y) - want[1]).abs() <= 1e-4);

        let back = invert(&m, got);
        prop_assert!((f64::from(back[0]) - u).abs() <= 0.05);
        prop_assert!((f64::from(back[1]) - v).abs() <= 0.05);
        let [right, left] = [0, 1].map(|i| invert(&m, keypoints[i]));
        prop_assert!((right[1] - left[1]).abs() <= 0.1);
        prop_assert!(right[0] < left[0]);
    }
}

// TC-UNIT-FACE-004: ROI lượt 2 = hộp bao landmark ×1,5, góc theo khóe mắt ngoài.
#[test]
fn roi_from_landmarks_encloses_the_face() {
    for roll in [0.0, 30.0, -30.0, 100.0] {
        let points = Synth { roll, ..FRONT }.landmarks(&SPACE);
        let roi = roi_from_landmarks(&points, &SPACE);
        assert!((roi.angle.to_degrees() + roll).abs() < 0.1, "roll {roll}");
        let m = roi.crop_to_analysis(256, &SPACE);
        for p in points.iter() {
            let c = invert(&m, p.xy());
            assert!(c.iter().all(|v| (0.0..=256.0).contains(v)), "roll {roll}");
        }
    }
}

// ───────────── Hai lượt ─────────────

// TC-UNIT-FACE-004: ánh xạ crop → ảnh trả đúng landmark ở mọi góc, một lượt là đủ khi ROI chuẩn.
#[test]
fn landmarks_return_to_image_space() {
    for roll in [0.0, 30.0, -30.0, 90.0, 180.0] {
        let face = Synth { roll, ..FRONT };
        let out = analyze(face);
        let error = max_error_px(&out.landmarks.unwrap(), &face.landmarks(&SPACE), &SPACE);
        assert!(error < 0.05, "roll {roll}: {error} px");
        assert_eq!(out.roi_passes, 1, "roll {roll}");
        assert_eq!(out.presence, Some(0.9));
    }
}

// TC-UNIT-FACE-004: ROI lệch > 10% cạnh hoặc > 5° thì chạy lại đúng một lần, trên ROI mới.
#[test]
fn second_pass_runs_once_when_the_roi_is_off() {
    let truth = FRONT.landmarks(&SPACE);
    // Dịch hộp theo tỉ lệ cạnh ROI; quay hai keypoint mắt quanh trung điểm.
    let run = |shift: f32, deg: f32| {
        let mut d = FRONT.detection(&SPACE);
        d.bbox.x += shift * roi_from_detection(&d, &SPACE).side / 6000.0;
        let [a, b] = [0, 1].map(|k| d.keypoints.0[k]);
        let half = (b.x - a.x) / 2.0;
        let (sin, cos) = deg.to_radians().sin_cos();
        for (k, sign) in [(0, -1.0), (1, 1.0)] {
            d.keypoints.0[k] = PointN {
                x: f32::midpoint(a.x, b.x) + sign * half * cos,
                y: a.y + sign * half * sin * 1.5,
            };
        }
        let stage = Stage::new(SPACE, &[FRONT]);
        let face = stage.run(vec![d], 16).0.remove(0);
        let crops = stage.crops.lock().unwrap().clone();
        assert_eq!(crops.len(), usize::from(face.roi_passes));
        let error = max_error_px(&face.landmarks.unwrap(), &truth, &SPACE);
        assert!(error < 0.05, "{error} px");
        crops
    };
    for (shift, deg, passes) in [
        (0.0, 0.0, 1),
        (0.09, 4.5, 1),
        (0.11, 0.0, 2),
        (-0.11, 0.0, 2),
        (0.0, 5.5, 2),
        (0.0, -5.5, 2),
    ] {
        let crops = run(shift, deg);
        assert_eq!(crops.len(), passes, "shift {shift}, {deg}°");
        if passes == 2 {
            let want = roi_from_landmarks(&truth, &SPACE).crop_to_analysis(256, &SPACE);
            let close = |a: &f32, b: &f32| (a - b).abs() < 1e-5;
            let pairs = crops[1].m.as_flattened().iter();
            assert!(pairs.zip(want.m.as_flattened()).all(|(a, b)| close(a, b)));
        }
    }
}

// TC-UNIT-FACE-004: góc ROI vòng qua ±180° không bị coi là lệch.
#[test]
fn upside_down_face_needs_one_pass() {
    for roll in [179.0, 180.0, -179.0] {
        assert_eq!(analyze(Synth { roll, ..FRONT }).roi_passes, 1);
    }
}

// TC-UNIT-FACE-004: điểm có mặt < 0,5 thì loại và đếm, không chạy lượt 2 (REQ-M03-05).
#[test]
fn absent_faces_are_rejected_and_counted() {
    let other = Synth {
        at: [1000.0, 1000.0],
        px_per_cm: 30.0,
        ..FRONT
    };
    let mut stage = Stage::new(SPACE, &[FRONT, other]);
    stage.presence = |i| if i == 0 { 0.49 } else { 0.5 };
    let mut off = FRONT.detection(&SPACE);
    off.bbox.x += 0.05;
    let (faces, rejected) = stage.run(vec![off, other.detection(&SPACE)], 16);
    assert_eq!((faces.len(), rejected), (1, 1));
    assert_eq!(faces[0].presence, Some(0.5));
    assert_eq!(stage.crops.lock().unwrap().len(), 2);
}

#[test]
fn cancel_is_reported() {
    let stage = Stage::new(SPACE, &[FRONT]);
    let cancel = CancellationToken::new();
    cancel.cancel();
    let dets = vec![FRONT.detection(&SPACE)];
    let out = landmark_faces(&stage, &stage.image(128, 1.0), &stage, dets, 16, &cancel);
    assert!(matches!(out, Err(FaceError::Cancelled)));
}

// ───────────── Thước đo, tư thế ─────────────

fn canonical_dist(a: u16, b: u16) -> f32 {
    let v = canonical();
    let (a, b) = (v[usize::from(a)], v[usize::from(b)]);
    (a[0] - b[0]).hypot(a[1] - b[1])
}

// TC-UNIT-FACE-004: iod/face_w/face_h theo px ảnh gốc, không đổi khi mặt xoay trong ảnh.
#[test]
fn sizes_are_in_original_pixels() {
    for roll in [0.0, 30.0, -75.0] {
        let f = analyze(Synth { roll, ..FRONT });
        for (name, got, want) in [
            ("iod", f.iod_px, canonical_dist(468, 473)),
            ("face_w", f.face_w_px, canonical_dist(234, 454)),
            ("face_h", f.face_h_px, canonical_dist(10, 152)),
        ] {
            assert!((got - 40.0 * want).abs() < 0.1, "{name}: {got}");
        }
    }
}

// TC-UNIT-FACE-004: dấu roll trên mặt xoay ±30°; dấu yaw/pitch theo quy ước của `Pose`.
#[test]
fn pose_signs() {
    for deg in [30.0, -30.0] {
        let roll = analyze(Synth { roll: deg, ..FRONT }).pose.roll_deg;
        assert!((roll - deg).abs() < 0.1, "roll {roll}");
        let yaw = analyze(Synth { yaw: deg, ..FRONT }).pose.yaw_deg;
        assert!((yaw - deg).abs() < 1.0, "yaw {yaw}");
        let pitch = analyze(Synth {
            pitch: deg,
            ..FRONT
        })
        .pose
        .pitch_deg;
        assert!((pitch - deg).abs() < 1.0, "pitch {pitch}");
    }
    // Keypoint 0 → 1 dốc lên phía phải ảnh = đầu nghiêng ngược chiều kim đồng hồ.
    let d = Synth {
        roll: 30.0,
        ..FRONT
    }
    .detection(&SPACE);
    assert!(d.keypoints.0[1].y < d.keypoints.0[0].y);
}

// TC-UNIT-FACE-004: sai số tư thế ≤ 10° (plan §2.4) khi quay kết hợp.
#[test]
fn pose_error_stays_within_ten_degrees() {
    let steps = [-30.0, -15.0, 0.0, 15.0, 30.0];
    let mut worst = [0.0_f32; 3];
    for yaw in steps {
        for pitch in steps {
            for roll in steps {
                let p = analyze(Synth {
                    roll,
                    yaw,
                    pitch,
                    ..FRONT
                })
                .pose;
                let error = [p.roll_deg - roll, p.yaw_deg - yaw, p.pitch_deg - pitch];
                worst
                    .iter_mut()
                    .zip(error)
                    .for_each(|(w, e)| *w = w.max(e.abs()));
            }
        }
    }
    assert!(worst.iter().all(|&e| e <= 10.0), "roll/yaw/pitch {worst:?}");
}

// TC-UNIT-FACE-004: chỉ số và tỉ lệ mặt chuẩn trong mã khớp bảng sinh ra (spec Q12).
#[test]
fn named_points_match_the_generated_table() {
    let nme: HashMap<_, _> = r::NME34.iter().copied().collect();
    assert_eq!((nme["nose_tip"], nme["chin"]), (4, 152));
    assert_eq!(
        (r::FACE_OVAL[0], r::IRIS_RIGHT_CENTER, r::IRIS_LEFT_CENTER),
        (10, 468, 473)
    );
    let v = canonical();
    let (nose, chin, cheek) = (v[4], v[152], v[usize::from(r::CHEEK_LEFT)]);
    let eye = v[usize::from(r::EYE_CORNER_OUTER_LEFT)];
    // NOSE_DEPTH, CHIN_NOSE, NOSE_EYE của metrics.rs
    for (got, want) in [
        ((nose[2] - cheek[2]) / cheek[0], 1.307_7),
        (nose[1] - chin[1], 8.940_2),
        (nose[2] - chin[2], 3.322_1),
        (eye[1] - nose[1], 3.127_2),
        (eye[2] - nose[2], -4.413_2),
    ] {
        assert!((got - want).abs() < 1e-3, "{got} ≠ {want}");
    }
}

// ───────────── face_id ─────────────

// TC-UNIT-FACE-004: cùng hộp → cùng mã; giá trị ghim vì mã được lưu trong sidecar.
#[test]
fn face_id_is_stable() {
    let b = RectN {
        x: 0.40,
        y: 0.30,
        w: 0.20,
        h: 0.30,
    };
    let near = RectN {
        x: 0.401,
        y: 0.301,
        ..b
    };
    let far = RectN { x: 0.45, ..b };
    assert_eq!(face_id_of(&b), face_id_of(&near));
    assert_ne!(face_id_of(&b), face_id_of(&far));
    // blake3(32i32 ‖ 29i32 ‖ 6i32, little-endian)[..8]
    let mut cells = Vec::new();
    for v in [32_i32, 29, 6] {
        cells.extend(v.to_le_bytes());
    }
    let hash = blake3::hash(&cells);
    let want = u64::from_le_bytes(hash.as_bytes()[..8].try_into().unwrap());
    assert_eq!(face_id_of(&b).0, want);
    assert_eq!(analyze(FRONT).face_id, analyze(FRONT).face_id);
}

// TC-UNIT-FACE-004: hai mặt nhỏ rơi cùng ô lượng tử vẫn có mã khác nhau, và ổn định.
#[test]
fn face_ids_are_unique_in_a_photo() {
    // Ô 1/64 rộng 94 px; hai mặt rộng 46 px cạnh nhau.
    let at = |x: f32| Synth {
        at: [x, 2000.0],
        px_per_cm: 3.0,
        ..FRONT
    };
    let faces = [at(2975.0), at(3025.0)];
    let dets = || {
        faces
            .iter()
            .map(|f| f.detection(&SPACE))
            .collect::<Vec<_>>()
    };
    assert_eq!(face_id_of(&dets()[0].bbox), face_id_of(&dets()[1].bbox));
    let ids = || {
        let (out, _) = Stage::new(SPACE, &faces).run(dets(), 16);
        out.iter().map(|f| f.face_id).collect::<Vec<_>>()
    };
    assert_ne!(ids()[0], ids()[1]);
    assert_eq!(ids(), ids());
}

// ───────────── Giới hạn số mặt, cờ ─────────────

// TC-UNIT-FACE-004: sắp theo diện tích; chỉ `max` mặt lớn nhất có landmark, còn lại chỉ hộp
// (REQ-M03-06).
#[test]
fn only_the_largest_faces_get_landmarks() {
    let faces: Vec<_> = [10.0, 30.0, 20.0, 15.0]
        .iter()
        .enumerate()
        .map(|(i, &px_per_cm)| Synth {
            at: [800.0 + 1400.0 * i as f32, 2000.0],
            px_per_cm,
            ..FRONT
        })
        .collect();
    let stage = Stage::new(SPACE, &faces);
    let dets = faces.iter().map(|f| f.detection(&SPACE)).collect();
    let (out, rejected) = stage.run(dets, 2);
    assert_eq!((out.len(), rejected), (4, 0));
    assert!(out.is_sorted_by(|a, b| a.bbox.w * a.bbox.h >= b.bbox.w * b.bbox.h));
    let with: Vec<_> = out.iter().map(|f| f.landmarks.is_some()).collect();
    assert_eq!(with, [true, true, false, false]);
    assert_eq!((out[3].roi_passes, out[3].presence), (0, None));
    assert!(!out[3].quality.too_small);
    // Không có landmark thì thước đo lấy từ keypoint và hộp.
    assert!((out[3].iod_px - 10.0 * canonical_dist(468, 473)).abs() < 0.1);
    assert!(out[3].face_w_px > 0.0 && out[3].face_h_px > 0.0);
}

// TC-UNIT-FACE-004: IOD < 12 px → `too_small`, không chạy landmark.
#[test]
fn small_faces_only_have_a_box() {
    let iod = canonical_dist(468, 473);
    for (px, small) in [(11.9, true), (12.1, false)] {
        let face = Synth {
            px_per_cm: px / iod,
            ..FRONT
        };
        let out = analyze(face);
        assert_eq!(out.quality.too_small, small, "{px} px");
        assert_eq!(out.landmarks.is_none(), small);
        assert_eq!(out.roi_passes == 0, small);
    }
    // Keypoint nói đủ lớn nhưng mống mắt đo được thì không: vẫn chỉ có hộp.
    let face = Synth {
        px_per_cm: 11.0 / iod,
        ..FRONT
    };
    let mut d = face.detection(&SPACE);
    d.keypoints.0[1].x += 4.0 / 6000.0;
    let out = Stage::new(SPACE, &[face]).run(vec![d], 16).0.remove(0);
    assert!(out.quality.too_small && out.landmarks.is_none());
    assert!(out.roi_passes > 0);
}

// TC-UNIT-FACE-004: mặt sát biên → `cut_by_frame` khi > 10% ROI ra ngoài; ≥ 20% landmark ra ngoài
// → `occluded_partial`.
#[test]
fn faces_cut_by_the_frame_are_flagged() {
    // Nửa bề rộng mặt ≈ 307 px, cạnh ROI ≈ 1060 px.
    for (x, cut, occluded) in [
        (3000.0, false, false),
        (450.0, false, false),
        (400.0, true, false),
        (100.0, true, true),
    ] {
        let q = analyze(Synth {
            at: [x, 2000.0],
            ..FRONT
        })
        .quality;
        assert_eq!(
            (q.cut_by_frame, q.occluded_partial),
            (cut, occluded),
            "x = {x}"
        );
    }
}

// TC-UNIT-FACE-004: `profile` khi |yaw| > 45° (REQ-M03-07), cả khi mũi đã vượt qua gò má.
#[test]
fn profile_flag() {
    for (yaw, want) in [
        (0.0, false),
        (40.0, false),
        (50.0, true),
        (-50.0, true),
        (70.0, true),
    ] {
        assert_eq!(
            analyze(Synth { yaw, ..FRONT }).quality.profile,
            want,
            "yaw {yaw}"
        );
    }
}

// TC-UNIT-FACE-004: `low_light` xét độ chói trước gain phơi sáng.
#[test]
fn low_light_flag() {
    let stage = Stage::new(SPACE, &[FRONT]);
    // sRGB 128 = 0,216 linear.
    for (grey, gain, want) in [
        (128, 1.0, false),
        (128, 4.0, false),
        (128, 4.5, true),
        (40, 1.0, true),
    ] {
        let image = stage.image(grey, gain);
        let dets = vec![FRONT.detection(&SPACE)];
        let cancel = CancellationToken::new();
        let (out, _) = landmark_faces(&stage, &image, &stage, dets, 16, &cancel).unwrap();
        assert_eq!(out[0].quality.low_light, want, "{grey} / {gain}");
    }
}

// ───────────── Adapter model ─────────────

fn lock_entry(id: &str) -> LockEntry {
    let models = ModelLock::parse(LOCK).unwrap().models;
    models.into_iter().find(|m| m.id == id).unwrap()
}

type Load =
    dyn Fn(&ResolvedModel, &Provider, Precision) -> Result<Box<dyn Session>, AiError> + Send + Sync;

/// `Host` tối thiểu, chỉ CPU: `files` là (id model → đường dẫn), `load` tạo session.
struct TestHost {
    dir: TempDir,
    files: HashMap<String, (LockEntry, PathBuf)>,
    load: Arc<Load>,
}
struct TestBackend(Arc<Load>);

impl Host for TestHost {
    fn backend(&self) -> Result<Box<dyn InferenceBackend>, AiError> {
        Ok(Box::new(TestBackend(Arc::clone(&self.load))))
    }
    fn selector(&self) -> ProviderSelector {
        ProviderSelector::new(Vec::new(), HealthFile::open(self.dir.path().join("h.json")))
    }
    fn resolve(&self, id: &str, precision: Precision) -> Result<ResolvedModel, AiError> {
        let (entry, path) = &self.files[id];
        let file = entry.files.iter().find(|f| f.precision == Some(precision));
        Ok(ResolvedModel {
            file: file.unwrap().clone(),
            entry: Arc::new(entry.clone()),
            path: path.clone(),
        })
    }
    fn prefs(&self) -> ProviderPrefs {
        ProviderPrefs::default()
    }
    fn blocklist(&self) -> Vec<BlocklistRule> {
        Vec::new()
    }
    fn runtime_changed(&self, _: RuntimeChanged) {}
}

impl InferenceBackend for TestBackend {
    fn name(&self) -> &'static str {
        "test"
    }
    fn probe(&self) -> Result<Vec<Provider>, AiError> {
        Ok(vec![])
    }
    fn load(
        &self,
        model: &ResolvedModel,
        provider: &Provider,
        precision: Precision,
    ) -> Result<Box<dyn Session>, AiError> {
        (self.0)(model, provider, precision)
    }
}

/// Trả landmark k = (k, k + pixel đầu, −k) và hai cờ khác nhau, đảo thứ tự output.
struct FakeSession(SessionStats);

impl Session for FakeSession {
    fn run(
        &mut self,
        inputs: &[TensorView<'_>],
        _: &CancellationToken,
    ) -> Result<Vec<TensorOwned>, AiError> {
        let [input] = inputs else {
            panic!("one input");
        };
        assert_eq!(
            (input.name, input.shape),
            ("input_12", &[1, 256, 256, 3][..])
        );
        let (lo, hi) = (input.data[0], input.data[1]);
        let points = (0..LANDMARK_COUNT as u16)
            .map(f32::from)
            .flat_map(|k| [k + lo, k + hi, -k])
            .collect();
        let tensor = |name: &str, data| TensorOwned {
            name: name.to_owned(),
            shape: vec![],
            data,
        };
        Ok(vec![
            tensor("Identity_2", vec![9.0]),
            tensor("Identity_1", vec![1.0]),
            tensor("Identity", points),
        ])
    }
    fn stats(&self) -> &SessionStats {
        &self.0
    }
    fn input_specs(&self) -> &[TensorSpec] {
        &[]
    }
    fn output_specs(&self) -> &[TensorSpec] {
        &[]
    }
}

fn fake_service() -> Arc<InferenceService> {
    let id = FaceLandmarks478::MODEL_ID;
    let host = TestHost {
        dir: tempfile::tempdir().unwrap(),
        files: HashMap::from([(id.to_owned(), (lock_entry(id), PathBuf::new()))]),
        load: Arc::new(|_, provider, precision| {
            Ok(Box::new(FakeSession(SessionStats {
                provider: Some(provider.clone()),
                precision: Some(precision),
                ..SessionStats::default()
            })))
        }),
    };
    Arc::new(InferenceService::new(host).unwrap())
}

// TC-UNIT-FACE-004: đầu vào [0, 1], đúng output theo lock thật, logit có mặt qua sigmoid.
#[test]
fn model_adapter_reads_the_locked_io() {
    let entry = lock_entry(FaceLandmarks478::MODEL_ID);
    let model = FaceLandmarks478::new(fake_service(), &entry, Priority::Interactive).unwrap();
    assert_eq!(model.input_size(), 256);
    let mut crop = vec![0; 256 * 256 * 3];
    crop[1] = 255;
    let (points, presence) = model.landmarks(&crop, &CancellationToken::new()).unwrap();
    assert!(
        points[7]
            == Point3N {
                x: 7.0,
                y: 8.0,
                z: -7.0
            }
    );
    assert!((presence - 0.731_058_6).abs() < 1e-6);
}

// TC-UNIT-FACE-004: entry lock không đúng I/O bị từ chối khi tạo adapter.
#[test]
fn wrong_model_io_is_rejected() {
    let service = fake_service();
    let bad = |change: fn(&mut LockEntry)| {
        let mut entry = lock_entry(FaceLandmarks478::MODEL_ID);
        change(&mut entry);
        let model = FaceLandmarks478::new(Arc::clone(&service), &entry, Priority::Interactive);
        assert!(matches!(model, Err(FaceError::Ai(AiError::Lock(_)))));
    };
    bad(|e| e.io = None);
    bad(|e| e.io.as_mut().unwrap().inputs[0].shape[1] = 192);
    bad(|e| e.io.as_mut().unwrap().outputs[0].shape[3] = 1404);
    bad(|e| e.io.as_mut().unwrap().outputs[1].shape[3] = 52);
    bad(|e| e.io.as_mut().unwrap().outputs.truncate(1));
}

// ───────────── Parity với pipeline tham chiếu của F03 trên model thật ─────────────

/// Ảnh sRGB 0..255.
struct Photo {
    w: u32,
    h: u32,
    px: Vec<[f32; 3]>,
}

impl Photo {
    fn read_ppm(path: &Path) -> Self {
        let bytes = std::fs::read(path).unwrap();
        let mut parts = bytes.splitn(4, u8::is_ascii_whitespace);
        assert_eq!(parts.next().unwrap(), b"P6");
        let mut int = || -> u32 {
            let s = std::str::from_utf8(parts.next().unwrap()).unwrap();
            s.parse().unwrap()
        };
        let (w, h) = (int(), int());
        let data = &bytes[bytes.len() - (w * h * 3) as usize..];
        let px = data
            .chunks_exact(3)
            .map(|p| [p[0], p[1], p[2]].map(f32::from));
        Self {
            w,
            h,
            px: px.collect(),
        }
    }

    /// Bilinear, tâm pixel ở i + ½, lặp biên.
    fn at(&self, x: f64, y: f64) -> [f32; 3] {
        let axis = |v: f64, n: u32| {
            let v = (v - 0.5).clamp(0.0, f64::from(n - 1));
            let i = v as usize;
            (i, (i + 1).min(n as usize - 1), (v - v.floor()) as f32)
        };
        let ((x0, x1, fx), (y0, y1, fy)) = (axis(x, self.w), axis(y, self.h));
        let p = |x: usize, y: usize| self.px[y * self.w as usize + x];
        let (a, b, c, d) = (p(x0, y0), p(x1, y0), p(x0, y1), p(x1, y1));
        std::array::from_fn(|k| {
            let (top, low) = (a[k] + (b[k] - a[k]) * fx, c[k] + (d[k] - c[k]) * fx);
            top + (low - top) * fy
        })
    }

    /// Ảnh `w × h`, mỗi pixel là `f(tâm pixel)`.
    fn draw(w: u32, h: u32, f: impl Fn(f64, f64) -> [f32; 3]) -> Self {
        let at = |i: u32| f(f64::from(i % w) + 0.5, f64::from(i / w) + 0.5);
        let px = (0..w * h).map(|i| at(i).map(f32::round)).collect();
        Self { w, h, px }
    }

    fn bytes(&self) -> Vec<u8> {
        self.px.iter().flatten().map(|&v| v as u8).collect()
    }

    /// Các biến thể của F03 `parity.py`, thêm `large` (mặt lớn hơn vùng chồng của ô P2).
    fn variants(&self) -> Vec<(&'static str, Self)> {
        let (w, h) = (self.w, self.h);
        let turn = |deg: f64| {
            let (s, c) = deg.to_radians().sin_cos();
            let (cx, cy) = (f64::from(w) / 2.0, f64::from(h) / 2.0);
            Self::draw(w, h, |x, y| {
                let (x, y) = (x - cx, y - cy);
                self.at(cx + x * c - y * s, cy + x * s + y * c)
            })
        };
        let tone = |f: fn(f32) -> f32| Self::draw(w, h, |x, y| self.at(x, y).map(f));
        let flip = Self::draw(w, h, |x, y| self.at(f64::from(w) - x, y));
        let closeup = Self::draw(512, 512, |x, y| {
            self.at(120.0 + x * 260.0 / 512.0, y * 260.0 / 512.0)
        });
        let wide = Self::draw(1024, 768, |x, y| {
            if (400.0..912.0).contains(&x) && (200.0..712.0).contains(&y) {
                self.at(x - 400.0, y - 200.0)
            } else {
                [60.0; 3]
            }
        });
        let large = Self::draw(4 * w, 4 * h, |x, y| self.at(x / 4.0, y / 4.0));
        vec![
            ("orig", tone(|v| v)),
            ("rot_p30", turn(30.0)),
            ("rot_m30", turn(-30.0)),
            ("flip", flip),
            ("backlit_dark", tone(|v| 255.0 * (v / 255.0).powf(2.2))),
            (
                "lowcontrast_bright",
                tone(|v| 64.0 + 0.5 * (1.4 * v).min(255.0)),
            ),
            ("face_closeup", closeup),
            ("small_in_wide", wide),
            ("large", large),
        ]
    }

    /// Linear Rec.2020, như A01 nhận.
    fn linear(&self) -> LinearImage {
        let eotf = |v: f32| {
            let v = v / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        let rec2020 = |p: &[f32; 3]| {
            let [r, g, b] = p.map(eotf);
            [
                0.627_404 * r + 0.329_283 * g + 0.043_313 * b,
                0.069_097 * r + 0.919_54 * g + 0.011_362 * b,
                0.016_391 * r + 0.088_013 * g + 0.895_595 * b,
                1.0,
            ]
        };
        LinearImage {
            w: self.w,
            h: self.h,
            data: self.px.iter().map(rec2020).collect(),
        }
    }
}

/// Lấy mẫu thẳng trên ảnh gốc, như `Image.transform(AFFINE, BILINEAR)` của `parity.py`.
impl AnalysisSource for Photo {
    fn analysis_image(&self, _: u32, _: &CancellationToken) -> Result<AnalysisImage, FaceError> {
        Err(FaceError::Source("not needed".into()))
    }
    fn sample_affine(
        &self,
        m: &Affine2,
        w: u32,
        h: u32,
        _: &CancellationToken,
    ) -> Result<Vec<u8>, FaceError> {
        let m = m.m.map(|r| r.map(f64::from));
        let crop = Self::draw(w, h, |x, y| {
            let [u, v] = m.map(|r| r[0] * x + r[1] * y + r[2]);
            self.at(u * f64::from(self.w), v * f64::from(self.h))
        });
        Ok(crop.bytes())
    }
}

/// Một lượt landmark theo `roi_crop` của `parity.py` (f64, viết độc lập với `Roi`): hộp
/// `[x, y, w, h]` và mắt phải, mắt trái theo px → 478 điểm px.
fn reference_pass(
    photo: &Photo,
    model: &FaceLandmarks478,
    [x, y, w, h]: [f64; 4],
    [right, left]: [[f64; 2]; 2],
) -> Vec<[f64; 2]> {
    let rot = -(right[1] - left[1]).atan2(left[0] - right[0]);
    let k = w.max(h) * 1.5 / 256.0;
    let (a, b) = (k * rot.cos(), -k * rot.sin());
    let (d, e) = (k * rot.sin(), k * rot.cos());
    let (c, f) = (x + w / 2.0 - 128.0 * (a + b), y + h / 2.0 - 128.0 * (d + e));
    let crop = Photo::draw(256, 256, |u, v| {
        photo.at(a * u + b * v + c, d * u + e * v + f)
    });
    let cancel = CancellationToken::new();
    let (points, _) = model.landmarks(&crop.bytes(), &cancel).unwrap();
    let to_image = |p: &Point3N| {
        let (u, v) = (f64::from(p.x), f64::from(p.y));
        [a * u + b * v + c, d * u + e * v + f]
    };
    points.iter().map(to_image).collect()
}

fn reference(photo: &Photo, model: &FaceLandmarks478, d: &Detection, passes: u8) -> Vec<[f64; 2]> {
    let (w, h) = (f64::from(photo.w), f64::from(photo.h));
    let rect = [
        f64::from(d.bbox.x) * w,
        f64::from(d.bbox.y) * h,
        f64::from(d.bbox.w) * w,
        f64::from(d.bbox.h) * h,
    ];
    let eyes = [0, 1].map(|i| {
        let k = d.keypoints.0[i];
        [f64::from(k.x) * w, f64::from(k.y) * h]
    });
    let first = reference_pass(photo, model, rect, eyes);
    if passes == 1 {
        return first;
    }
    let fold = |i: usize, f: fn(f64, f64) -> f64| first.iter().map(|p| p[i]).reduce(f).unwrap();
    let (x, y) = (fold(0, f64::min), fold(1, f64::min));
    let rect = [x, y, fold(0, f64::max) - x, fold(1, f64::max) - y];
    reference_pass(photo, model, rect, [first[33], first[263]])
}

/// Lệch trung bình của 478 điểm, theo phần IOD của `want`.
fn nme(got: &[[f64; 2]], want: &[[f64; 2]]) -> f64 {
    let dist = |a: &[f64; 2], b: &[f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
    let sum: f64 = got.iter().zip(want).map(|(a, b)| dist(a, b)).sum();
    sum / want.len() as f64 / dist(&want[468], &want[473])
}

fn points_px(face: &Face, photo: &Photo) -> Vec<[f64; 2]> {
    let (w, h) = (f64::from(photo.w), f64::from(photo.h));
    let points = face.landmarks.as_ref().unwrap().iter();
    points
        .map(|p| [f64::from(p.x) * w, f64::from(p.y) * h])
        .collect()
}

/// ONNX Runtime thật trên CPU với hai model trong `dir`.
fn real_service(dir: &Path) -> Arc<InferenceService> {
    let model = |id: &str, name: &str| {
        let path = dir.join(name);
        let mut entry = lock_entry(id);
        // ONNX chuyển lại không trùng byte với bản ghim trong lock (`conversion`).
        let digest = Sha256::digest(std::fs::read(&path).unwrap());
        for file in &mut entry.files {
            file.sha256 = digest.into();
        }
        (id.to_owned(), (entry, path))
    };
    let ort = OrtBackend::new(std::env::var_os("ORT_DYLIB_PATH").unwrap().into());
    let host = TestHost {
        dir: tempfile::tempdir().unwrap(),
        files: HashMap::from([
            model(BlazeFaceShort::MODEL_ID, "face_detector.fp32.onnx"),
            model(FaceLandmarks478::MODEL_ID, "face_landmarks.fp32.onnx"),
        ]),
        load: Arc::new(move |model, provider, precision| ort.load(model, provider, precision)),
    };
    Arc::new(InferenceService::new(host).unwrap())
}

// TC-UNIT-FACE-004: tầng ROI (cả hai lượt) khớp công thức của F03 `parity.py`. Session giả trả điểm
// cố định theo px crop nên không cần model thật.
#[test]
fn roi_stage_matches_the_f03_reference() {
    let entry = lock_entry(FaceLandmarks478::MODEL_ID);
    let model = FaceLandmarks478::new(fake_service(), &entry, Priority::Interactive).unwrap();
    let photo = Photo::draw(900, 700, |x, y| [x as f32 / 4.0, y as f32 / 4.0, 90.0]);
    let image = AnalysisImage {
        w: photo.w,
        h: photo.h,
        rgb8: photo.bytes(),
        space: space(photo.w, photo.h),
        exposure_gain: 1.0,
        ctx_hash: [0; 32],
    };
    let cancel = CancellationToken::new();
    let mut passes = Vec::new();
    // Đường mắt của điểm giả dốc 45° trong crop nên góc lượt 2 luôn khác lượt 1.
    for roll in [0.0, 30.0, -30.0, 150.0] {
        let face = Synth {
            at: [450.0, 350.0],
            px_per_cm: 25.0,
            roll,
            ..FRONT
        };
        let d = face.detection(&image.space);
        let (faces, _) = landmark_faces(&photo, &image, &model, vec![d], 16, &cancel).unwrap();
        let want = reference(&photo, &model, &d, faces[0].roi_passes);
        let error = nme(&points_px(&faces[0], &photo), &want);
        assert!(error < 1e-3, "roll {roll}: {error}");
        passes.push(faces[0].roi_passes);
    }
    assert_eq!(passes, [2; 4]);
}

// TC-UNIT-FACE-004, DoD T-M03-06: ROI + landmark so với pipeline tham chiếu F03, NME ≤ 0,5% IOD.
// `LITERAW_FACE_PARITY` chứa hai tệp ONNX (artefact `models-converted` của CI model-qa) và
// `portrait.ppm` (ảnh NASA public domain của F03, `skimage.data.astronaut`).
#[test]
#[ignore = "needs ORT_DYLIB_PATH and LITERAW_FACE_PARITY"]
fn parity_with_the_f03_reference() {
    let dir = PathBuf::from(std::env::var_os("LITERAW_FACE_PARITY").unwrap());
    let service = real_service(&dir);
    let entry = lock_entry(BlazeFaceShort::MODEL_ID);
    let detector =
        BlazeFaceShort::new(Arc::clone(&service), &entry, Priority::Interactive, 0.5).unwrap();
    let entry = lock_entry(FaceLandmarks478::MODEL_ID);
    let model = FaceLandmarks478::new(service, &entry, Priority::Interactive).unwrap();
    let cancel = CancellationToken::new();

    let blank = model
        .landmarks(&vec![90; 256 * 256 * 3], &cancel)
        .unwrap()
        .1;
    println!("presence of a grey crop: {blank:.4}");

    let mut worst = 0.0_f64;
    for (name, photo) in Photo::read_ppm(&dir.join("portrait.ppm")).variants() {
        let l0 = photo.linear();
        let mut pyramid = PreviewPyramid::new(photo.w, photo.h);
        pyramid.build_from(0, &l0).unwrap();
        let Homography { h, h_inv } = Homography::IDENTITY;
        let map = GeomMap {
            src_size: (photo.w, photo.h),
            out_size: (photo.w, photo.h),
            out_scale: 1.0,
            lens: None,
            orient: Orientation::from_exif(1),
            h,
            h_inv,
            crop: CropRect {
                x: 0.0,
                y: 0.0,
                w: 1.0,
                h: 1.0,
                angle_deg: 0.0,
            },
        };
        let src = PyramidSource::new(&pyramid, Some(&l0), &map, "b3:aa", [0; 32]).unwrap();
        let image = src.analysis_image(2048, &cancel).unwrap();
        let dets = detect_multiscale(&src, &image.space, &detector, false, &cancel).unwrap();
        let faces = |src: &dyn AnalysisSource| {
            landmark_faces(src, &image, &model, dets.clone(), 16, &cancel).unwrap()
        };
        // Cùng cách lấy mẫu với tham chiếu, rồi nguồn A01 thật (pyramid + gain phơi sáng).
        let (plain, rejected) = faces(&photo);
        let (real, _) = faces(&src);
        let face = &plain[0];
        let det = dets.iter().find(|d| d.bbox == face.bbox).unwrap();
        let want = reference(&photo, &model, det, face.roi_passes);
        let error = nme(&points_px(face, &photo), &want);
        let with_a01 = nme(&points_px(&real[0], &photo), &want);
        println!(
            "{name}: {} faces, {rejected} rejected, presence {:.4}, passes {}, NME {:.4}%, \
             with A01 {:.3}%, IOD {:.1} px, roll {:.1} yaw {:.1} pitch {:.1}, {:?}",
            plain.len(),
            face.presence.unwrap(),
            face.roi_passes,
            100.0 * error,
            100.0 * with_a01,
            face.iod_px,
            face.pose.roll_deg,
            face.pose.yaw_deg,
            face.pose.pitch_deg,
            face.quality,
        );
        worst = worst.max(error);
    }
    assert!(worst <= 0.005, "NME {worst}");
    assert!(blank < 0.5);
}
