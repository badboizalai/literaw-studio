//! SPEC-M05 T-M05-04 — chọn chủ thể trên fixture tổng hợp.
#![allow(clippy::unwrap_used)]

use literaw_ai::{
    face::{
        Affine2, AnalysisImage, AnalysisSource, AnalysisSpace, Face, FaceError, FaceId,
        FaceQuality, FaceSet, FaceTimings, Keypoints6, PointN, Pose, RectN,
    },
    parsing::{MaskPlane, MaskSource, ParseError},
    runtime::{AiError, Precision, ProviderClass},
};
use literaw_core::analysis::{parsing::global_to_analysis, seg::segment_subject};
use tokio_util::sync::CancellationToken;

const W: usize = 160;
const H: usize = 120;
const SPACE: AnalysisSpace = AnalysisSpace {
    width_px_full: 320,
    height_px_full: 240,
    orientation: 1,
    lens_profile_hash: [0; 32],
};

struct Product;

impl AnalysisSource for Product {
    fn analysis_image(&self, _: u32, _: &CancellationToken) -> Result<AnalysisImage, FaceError> {
        let rgb8 = (0..H)
            .flat_map(|y| {
                (0..W).flat_map(move |x| {
                    if (52..108).contains(&x) && (38..82).contains(&y) {
                        if (x / 4 + y / 4) % 2 == 0 {
                            [240, 156, 80]
                        } else {
                            [205, 116, 52]
                        }
                    } else {
                        [96, 102, 120]
                    }
                })
            })
            .collect();
        Ok(AnalysisImage {
            w: 160,
            h: 120,
            rgb8,
            space: SPACE,
            exposure_gain: 1.0,
            ctx_hash: [0; 32],
        })
    }

    fn sample_affine(
        &self,
        _: &Affine2,
        _: u32,
        _: u32,
        _: &CancellationToken,
    ) -> Result<Vec<u8>, FaceError> {
        panic!("subject selection does not request ROI crops")
    }
}

fn face(cx: f32, cy: f32, side: f32) -> Face {
    Face {
        face_id: FaceId(0),
        bbox: RectN {
            x: cx - side / 2.0,
            y: cy - side / 2.0,
            w: side,
            h: side,
        },
        score: 0.9,
        presence: None,
        keypoints: Keypoints6([PointN { x: 0.0, y: 0.0 }; 6]),
        landmarks: None,
        iod_px: 12.0,
        face_w_px: 10.0,
        face_h_px: 10.0,
        pose: Pose {
            roll_deg: 0.0,
            yaw_deg: 0.0,
            pitch_deg: 0.0,
        },
        quality: FaceQuality::default(),
        roi_passes: 0,
    }
}

fn faces(faces: Vec<Face>) -> FaceSet {
    FaceSet {
        faces,
        space: SPACE,
        rejected_count: 0,
        models: vec![],
        precision: Precision::Fp32,
        provider_class: ProviderClass::Cpu,
        impl_version: 1,
        timings_ms: FaceTimings::default(),
    }
}

fn person_plane(rectangles: &[(std::ops::Range<usize>, std::ops::Range<usize>, u8)]) -> MaskPlane {
    let mut data = vec![0; W * H];
    for (xs, ys, alpha) in rectangles {
        for y in ys.clone() {
            data[y * W + xs.start..y * W + xs.end].fill(*alpha);
        }
    }
    MaskPlane::new(
        160,
        120,
        global_to_analysis(160, 120),
        data.into(),
        0.9,
        MaskSource::Segmenter,
    )
}

// TC-UNIT-SEG-004
#[test]
fn selects_two_main_people_by_face_area_and_preserves_diagonal_connections() {
    let person = person_plane(&[
        (4..36, 16..72, 224),
        (36..40, 72..76, 181), // Diagonal contact, including on the quarter grid.
        (60..92, 32..92, 207),
        (92..99, 32..92, 64),    // Soft edge, two grid cells wide.
        (112..144, 20..84, 239), // Large body with a face below the 25% cutoff.
        (105..112, 20..84, 64),  // Its soft edge goes with it.
    ]);
    let a02 = faces(vec![
        face(0.125, 0.25, 0.1),
        face(0.475, 0.4, 0.05), // Exactly 25% of the largest face.
        face(0.80, 0.3, 0.03),
    ]);
    let subject =
        segment_subject(&Product, Some(&a02), Ok(&person), &CancellationToken::new()).unwrap();
    let expected = person_plane(&[
        (4..36, 16..72, 224),
        (36..40, 72..76, 181),
        (60..92, 32..92, 207),
        (92..99, 32..92, 64),
    ]);
    assert_eq!(subject.plane.source, MaskSource::Segmenter);
    assert_eq!(subject.plane.to_analysis, person.to_analysis);
    assert_eq!(subject.plane.data, expected.data);
    assert!(!subject.suggestion());
}

// TC-UNIT-SEG-004
#[test]
fn faceless_components_need_both_a_quarter_of_the_largest_area_and_center_contact() {
    let person = person_plane(&[
        (0..16, 16..80, 255),  // Largest, but entirely outside the center 60%.
        (20..36, 36..52, 210), // 25% of the largest. Its centroid is outside the center.
        (60..72, 60..76, 255), // Central, but below 25%.
    ]);
    let expected = person_plane(&[(20..36, 36..52, 210)]);
    let subject = segment_subject(
        &Product,
        Some(&faces(vec![])),
        Ok(&person),
        &CancellationToken::new(),
    )
    .unwrap();
    assert_eq!(subject.plane.data, expected.data);
}

// TC-UNIT-SEG-004
#[test]
fn only_a_successful_empty_face_set_can_trigger_the_classic_suggestion() {
    // 160 foreground pixels, below 1% of the frame.
    let below = person_plane(&[(64..80, 52..62, 255)]);
    let empty = faces(vec![]);
    let portrait = faces(vec![face(0.45, 0.45, 0.1)]);
    let cancel = CancellationToken::new();
    let run = |threads, person| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap()
            .install(|| segment_subject(&Product, Some(&empty), person, &cancel).unwrap())
    };
    let classic = run(1, Ok(&below));
    let unavailable = || {
        Err(AiError::ModelRequired {
            model_id: "fixture".into(),
            size_bytes: 1,
        }
        .into())
    };
    let repeat = run(4, unavailable());
    assert!(classic.plane == repeat.plane);
    assert_eq!(
        classic.plane.confidence.to_bits(),
        repeat.plane.confidence.to_bits()
    );
    assert_eq!(classic.plane.source, MaskSource::Classic);
    assert!((0.0..=0.6).contains(&classic.plane.confidence));
    assert!(classic.suggestion());
    assert_eq!((classic.plane.w, classic.plane.h), (320, 240));
    assert!(classic.plane.data[120 * 320 + 160] >= 128);
    assert!(classic.plane.data[15 * 320 + 15] < 128);
    let (intersection, union) =
        classic
            .plane
            .data
            .iter()
            .enumerate()
            .fold((0, 0), |(i, u), (pixel, &alpha)| {
                let expected =
                    (104..216).contains(&(pixel % 320)) && (76..164).contains(&(pixel / 320));
                let selected = alpha >= 128;
                (
                    i + u32::from(expected && selected),
                    u + u32::from(expected || selected),
                )
            });
    assert!(100 * intersection >= 70 * union, "{intersection} / {union}");

    let at_cutoff = person_plane(&[(64..80, 48..60, 128)]);
    let subject = segment_subject(&Product, Some(&empty), Ok(&at_cutoff), &cancel).unwrap();
    assert_eq!(subject.plane.source, MaskSource::Segmenter);
    assert_eq!(subject.plane.data, at_cutoff.data);

    for a02 in [Some(&portrait), None] {
        let subject = segment_subject(&Product, a02, Ok(&below), &cancel).unwrap();
        assert_eq!(subject.plane.source, MaskSource::Segmenter);
        assert!(subject.plane.low_confidence);
        assert!(subject.plane.data.iter().all(|&a| a == 0));
        assert!(matches!(
            segment_subject(&Product, a02, unavailable(), &cancel),
            Err(ParseError::Ai(AiError::ModelRequired { .. }))
        ));
    }
    assert!(matches!(
        segment_subject(&Product, Some(&empty), Err(ParseError::Cancelled), &cancel),
        Err(ParseError::Cancelled)
    ));
}
