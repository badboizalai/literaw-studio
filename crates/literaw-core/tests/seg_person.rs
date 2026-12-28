//! SPEC-M05 T-M05-02 — hình học ROI thân và tham chiếu CPU với fixture.
#![allow(clippy::unwrap_used)]

use std::sync::Mutex;

use literaw_ai::{
    face::{
        Affine2, AnalysisImage, AnalysisSource, AnalysisSpace, Face, FaceError, FaceId,
        FaceQuality, FaceSet, FaceTimings, Keypoints6, PointN, Pose, RectN,
    },
    parsing::{
        Capability, MaskClass, MaskSource, ParseError, PersonSegmenter, SelfieSegmenter,
        resize_rgb8_stretch_256,
    },
    runtime::{Precision, ProviderClass},
};
use literaw_core::{analysis::seg::segment_person, graph::ANALYSIS_LONG_EDGE};
use tokio_util::sync::CancellationToken;

const W: u16 = 240;
const H: u16 = 160;
const SPACE: AnalysisSpace = AnalysisSpace {
    width_px_full: W as u32,
    height_px_full: H as u32,
    orientation: 1,
    lens_profile_hash: [0; 32],
};

#[derive(Default)]
struct Fixture {
    crops: Mutex<Vec<Affine2>>,
    passes: Mutex<Vec<(u32, u32)>>,
}

impl AnalysisSource for Fixture {
    fn analysis_image(
        &self,
        long_edge: u32,
        _: &CancellationToken,
    ) -> Result<AnalysisImage, FaceError> {
        assert_eq!(long_edge, ANALYSIS_LONG_EDGE);
        Ok(AnalysisImage {
            w: W.into(),
            h: H.into(),
            rgb8: [51, 0, 0].repeat(usize::from(W) * usize::from(H)),
            space: SPACE,
            exposure_gain: 1.0,
            ctx_hash: [0; 32],
        })
    }

    fn sample_affine(
        &self,
        affine: &Affine2,
        w: u32,
        h: u32,
        _: &CancellationToken,
    ) -> Result<Vec<u8>, FaceError> {
        assert_eq!((w, h), (256, 256));
        self.crops.lock().unwrap().push(*affine);
        // Hai nửa ROI có xác suất khác nhau để kiểm cả warp ngược.
        let row = [[204, 0, 0].repeat(128), [255, 0, 0].repeat(128)].concat();
        Ok(row.repeat(256))
    }
}

impl PersonSegmenter for Fixture {
    fn model_id(&self) -> &'static str {
        SelfieSegmenter::MODEL_ID
    }

    fn infer(
        &self,
        rgb8: &[u8],
        w: u32,
        h: u32,
        _: &CancellationToken,
    ) -> Result<Vec<f32>, ParseError> {
        self.passes.lock().unwrap().push((w, h));
        let tensor = resize_rgb8_stretch_256(rgb8, w, h)?;
        Ok(tensor.chunks_exact(3).map(|rgb| rgb[0]).collect())
    }
}

fn face(x: f32, y: f32, w: f32, h: f32, roll_deg: f32) -> Face {
    Face {
        face_id: FaceId(0),
        bbox: RectN {
            x: (x - w / 2.0) / f32::from(W),
            y: (y - h / 2.0) / f32::from(H),
            w: w / f32::from(W),
            h: h / f32::from(H),
        },
        score: 0.9,
        presence: None,
        keypoints: Keypoints6([PointN { x: 0.0, y: 0.0 }; 6]),
        landmarks: None,
        iod_px: 12.0,
        face_w_px: w,
        face_h_px: h,
        pose: Pose {
            roll_deg,
            yaw_deg: 0.0,
            pitch_deg: 0.0,
        },
        quality: FaceQuality::default(),
        roi_passes: 0,
    }
}

fn face_set(faces: Vec<Face>) -> FaceSet {
    FaceSet {
        faces,
        space: SPACE,
        rejected_count: 0,
        models: Vec::new(),
        precision: Precision::Fp32,
        provider_class: ProviderClass::Cpu,
        impl_version: 1,
        timings_ms: FaceTimings::default(),
    }
}

fn crop_point(affine: Affine2, x: f32, y: f32) -> [f32; 2] {
    let p = affine.apply(PointN { x, y });
    [p.x * f32::from(W), p.y * f32::from(H)]
}

fn close(actual: f32, expected: f32) {
    assert!((actual - expected).abs() < 1e-3, "{actual} != {expected}");
}

// TC-UNIT-SEG-002
#[test]
fn rotated_body_roi_warps_and_feathers_on_the_oriented_grid() {
    let fixture = Fixture::default();
    let cancel = CancellationToken::new();
    let faces = face_set(vec![face(110.0, 55.0, 10.0, 10.0, 30.0)]);
    let mask = segment_person(&fixture, Some(&faces), &fixture, "fixture", &cancel).unwrap();
    let crop = fixture.crops.lock().unwrap()[0];
    let center = crop_point(crop, 128.0, 128.0);
    let right = crop_point(crop, 256.0, 128.0);
    close(center[0], 122.5);
    close(center[1], 76.650_635);
    close(right[0] - center[0], 34.641_018);
    close(right[1] - center[1], -20.0);

    let plane = &mask.global[&MaskClass::Person];
    assert_eq!((plane.w, plane.h), (W.into(), H.into()));
    assert_eq!(plane.source, MaskSource::Segmenter);
    let at = |x: usize, y: usize| plane.data[y * usize::from(W) + x];
    assert_eq!(at(102, 87), 173); // (0,25 × 0,2 + 0,8) / 1,25
    assert_eq!(at(143, 65), 214); // (0,25 × 0,2 + 1,0) / 1,25
    assert!(
        (55..210).contains(&at(154, 57)),
        "feather near the rotated right edge"
    );
    assert_eq!(at(0, 0), 51);
}

// TC-UNIT-SEG-002
#[test]
fn roi_stays_inside_frame_and_keeps_its_square_shape() {
    for (face_h, expected_side) in [(10.0, 80.0), (60.0, f32::from(H) / 2.0_f32.sqrt())] {
        let fixture = Fixture::default();
        let roll = if face_h < 20.0 { 30.0 } else { 45.0 };
        let faces = face_set(vec![face(230.0, 145.0, 12.0, face_h, roll)]);
        segment_person(
            &fixture,
            Some(&faces),
            &fixture,
            "fixture",
            &CancellationToken::new(),
        )
        .unwrap();
        let crop = fixture.crops.lock().unwrap()[0];
        let a = crop_point(crop, 0.0, 0.0);
        for (u, v) in [(0.0, 256.0), (256.0, 0.0)] {
            let b = crop_point(crop, u, v);
            close((b[0] - a[0]).hypot(b[1] - a[1]), expected_side);
        }
        for (u, v) in [(0.0, 0.0), (0.0, 256.0), (256.0, 0.0), (256.0, 256.0)] {
            let [x, y] = crop_point(crop, u, v);
            assert!((-0.001..=240.001).contains(&x));
            assert!((-0.001..=160.001).contains(&y));
        }
        close(crop_point(crop, 256.0, 256.0)[0], f32::from(W));
        close(crop_point(crop, 0.0, 256.0)[1], f32::from(H));
    }
}

// TC-UNIT-SEG-002
#[test]
fn selects_six_largest_usable_faces_and_falls_back_to_the_full_frame() {
    let fixture = Fixture::default();
    let cancel = CancellationToken::new();
    let mut invalid = face(120.0, 30.0, 80.0, 30.0, f32::NAN);
    invalid.face_id = FaceId(99);
    let group = face_set(
        (1..=10_u16)
            .map(|i| face(20.0 * f32::from(i), 30.0, f32::from(i), 4.0, 0.0))
            .chain([invalid.clone()])
            .collect(),
    );
    segment_person(&fixture, Some(&group), &fixture, "fixture", &cancel).unwrap();
    let crops = fixture.crops.into_inner().unwrap();
    assert_eq!(crops.len(), 6);
    for (crop, x) in crops
        .into_iter()
        .zip([200.0, 180.0, 160.0, 140.0, 120.0, 100.0])
    {
        close(crop_point(crop, 128.0, 128.0)[0], x);
    }
    assert_eq!(
        fixture.passes.into_inner().unwrap(),
        [(W.into(), H.into())]
            .into_iter()
            .chain([(256, 256); 6])
            .collect::<Vec<_>>()
    );

    let empty = face_set(vec![]);
    let unusable = face_set(vec![invalid]);
    for faces in [None, Some(&empty), Some(&unusable)] {
        let fixture = Fixture::default();
        let mask = segment_person(&fixture, faces, &fixture, "fixture", &cancel).unwrap();
        assert!(fixture.crops.into_inner().unwrap().is_empty());
        assert_eq!(fixture.passes.into_inner().unwrap(), [(W.into(), H.into())]);
        assert_eq!(mask.capability, Capability::Reduced);
        assert_eq!(mask.models, ["mediapipe-selfie-segmenter@fixture"]);
        assert!(mask.faces.is_empty() && mask.face_owner.is_none());
        assert_eq!(mask.global.len(), 1);
        assert!(
            mask.global[&MaskClass::Person]
                .data
                .iter()
                .all(|&v| v == 51)
        );
        assert!(mask.global[&MaskClass::Person].low_confidence);
        assert_eq!(mask.faceset_hash == [0; 32], faces.is_none());
    }
}

// TC-UNIT-SEG-001
#[test]
fn cpu_fixture_person_plane_is_bit_identical_across_runs() {
    let faces = face_set(vec![
        face(96.0, 30.0, 18.0, 12.0, -12.0),
        face(108.0, 42.0, 15.0, 10.0, 23.0),
    ]);
    let run = |threads| {
        let fixture = Fixture::default();
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap()
            .install(|| {
                segment_person(
                    &fixture,
                    Some(&faces),
                    &fixture,
                    "fixture",
                    &CancellationToken::new(),
                )
                .unwrap()
            })
    };
    let first = run(1);
    let plane = &first.global[&MaskClass::Person];
    assert!(plane.data.iter().any(|&v| v >= 128));
    for threads in [4, 8] {
        let next = run(threads);
        assert!(next == first);
        assert_eq!(
            next.global[&MaskClass::Person].confidence.to_bits(),
            plane.confidence.to_bits()
        );
    }
}
