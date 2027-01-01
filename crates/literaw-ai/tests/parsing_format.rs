#![allow(clippy::unwrap_used)]

use std::{collections::BTreeMap, sync::Arc};

use literaw_ai::{
    face::{Affine2, FaceId},
    parsing::{Capability, FaceMasks, MaskClass, MaskPlane, MaskSet, MaskSource, ParseError},
};

fn sample() -> MaskSet {
    let transform = Affine2 {
        m: [[0.5, -0.0, 0.2], [0.0, 1.0, 0.3]],
    };
    let plane =
        |data, confidence, source| MaskPlane::new(2, 1, transform, data, confidence, source);
    MaskSet {
        capability: Capability::Full,
        faceset_hash: [42; 32],
        mask_w: 2,
        mask_h: 1,
        global: BTreeMap::from([(
            MaskClass::FaceSkin,
            plane(Arc::from([10, 200]), 0.75, MaskSource::Multiclass),
        )]),
        faces: vec![FaceMasks {
            face_id: FaceId(51),
            planes: BTreeMap::from([(
                MaskClass::Protect,
                plane(Arc::from([245, 55]), 0.5, MaskSource::Polygon),
            )]),
        }],
        face_owner: Some(plane(Arc::from([0, 255]), 1.0, MaskSource::Multiclass)),
        models: vec!["person@1".into(), "parts@2".into()],
        impl_version: 1,
    }
}

// TC-UNIT-PARSE-001
#[test]
fn round_trips_lrmk_v1_with_raw_planes_and_stable_offsets() {
    let set = sample();
    let bytes = set.to_bytes();
    assert_eq!(&bytes[..8], b"LRMK\x01\x00\x03\x00");
    assert_eq!(&bytes[56..58], &16_u16.to_le_bytes());
    let table = 58 + 16 + 8;
    assert_eq!(&bytes[table..table + 4], &[1, 255, 255, 0]);
    assert_eq!(&bytes[table + 40..table + 48], &0_u64.to_le_bytes());
    assert_eq!(&bytes[table + 48..table + 52], &[24, 0, 0, 2]);
    assert_eq!(&bytes[table + 88..table + 96], &2_u64.to_le_bytes());
    assert_eq!(&bytes[table + 96..table + 100], &[255, 255, 255, 0]);
    assert_eq!(&bytes[table + 144..], &[10, 200, 245, 55, 0, 255]);
    let decoded = MaskSet::from_bytes(&bytes).unwrap();
    assert!(decoded == set);
    assert_eq!(decoded.to_bytes(), bytes);
}

// TC-UNIT-PARSE-001
#[test]
fn rejects_truncated_and_malformed_lrmk() {
    let bytes = sample().to_bytes();
    for end in 0..bytes.len() {
        assert!(matches!(
            MaskSet::from_bytes(&bytes[..end]),
            Err(ParseError::BadCache(_))
        ));
    }
    let table = 82;
    for (offset, replacement) in [
        (0, &b"BAD!"[..]),
        (4, &2_u16.to_le_bytes()),
        (6, &[255]),
        (7, &[1]),
        (8, &8193_u32.to_le_bytes()),
        (16, &33_u16.to_le_bytes()),
        (18, &513_u16.to_le_bytes()),
        (56, &u16::MAX.to_le_bytes()),
        (58, &[255]),
        (table, &[254]),
        (table + 3, &[255]),
        (table + 4, &f32::NAN.to_le_bytes()),
        (table + 8, &8193_u32.to_le_bytes()),
        (table + 16, &f32::INFINITY.to_le_bytes()),
        (table + 40, &u64::MAX.to_le_bytes()),
        (table + 48 + 1, &1_u16.to_le_bytes()),
        (table + 48 + 40, &0_u64.to_le_bytes()),
    ] {
        let mut malformed = bytes.clone();
        malformed[offset..offset + replacement.len()].copy_from_slice(replacement);
        assert!(
            matches!(
                MaskSet::from_bytes(&malformed),
                Err(ParseError::BadCache(_))
            ),
            "offset {offset}"
        );
    }
}

// TC-UNIT-PARSE-001
#[test]
fn round_trips_lrmk_v1_with_m05_person_subject_and_sky_classes() {
    assert_eq!(MaskClass::Person.as_u8(), 8);
    assert_eq!(MaskClass::Subject.as_u8(), 25);
    assert_eq!(MaskClass::Sky.as_u8(), 26);
    assert_eq!(MaskClass::from_u8(8), Some(MaskClass::Person));
    assert_eq!(MaskClass::from_u8(25), Some(MaskClass::Subject));
    assert_eq!(MaskClass::from_u8(26), Some(MaskClass::Sky));
    assert_eq!(MaskClass::Subject.as_snake_case(), "subject");
    assert_eq!(MaskClass::Sky.as_snake_case(), "sky");
    assert!(!MaskClass::Subject.is_per_face());
    assert!(!MaskClass::Sky.is_per_face());
    assert!(!MaskClass::Subject.is_derived());
    assert!(!MaskClass::Sky.is_derived());

    let transform = Affine2 {
        m: [[0.5, 0.0, 0.0], [0.0, 0.5, 0.0]],
    };
    let sky_set = MaskSet {
        capability: Capability::Basic,
        faceset_hash: [0; 32],
        mask_w: 2,
        mask_h: 2,
        global: BTreeMap::from([(
            MaskClass::Sky,
            MaskPlane::new(
                2,
                2,
                transform,
                Arc::from([255, 240, 10, 0]),
                0.88,
                MaskSource::Classic,
            ),
        )]),
        faces: Vec::new(),
        face_owner: None,
        models: Vec::new(),
        impl_version: 1,
    };
    let sky_bytes = sky_set.to_bytes();
    assert_eq!(&sky_bytes[..8], b"LRMK\x01\x00\x01\x00");
    let decoded_sky = MaskSet::from_bytes(&sky_bytes).unwrap();
    assert!(decoded_sky == sky_set);
    assert_eq!(decoded_sky.to_bytes(), sky_bytes);
    assert_eq!(
        decoded_sky
            .plane(MaskClass::Sky, None)
            .unwrap()
            .data
            .as_ref(),
        &[255, 240, 10, 0]
    );

    let seg_set = MaskSet {
        capability: Capability::Reduced,
        faceset_hash: [7; 32],
        mask_w: 2,
        mask_h: 2,
        global: BTreeMap::from([
            (
                MaskClass::Person,
                MaskPlane::new(
                    2,
                    2,
                    transform,
                    Arc::from([0, 255, 255, 0]),
                    0.95,
                    MaskSource::Segmenter,
                ),
            ),
            (
                MaskClass::Subject,
                MaskPlane::new(
                    2,
                    2,
                    transform,
                    Arc::from([0, 255, 128, 0]),
                    0.91,
                    MaskSource::Segmenter,
                ),
            ),
        ]),
        faces: Vec::new(),
        face_owner: None,
        models: vec!["mediapipe-selfie-segmenter@1.0.0".into()],
        impl_version: 1,
    };
    let seg_bytes = seg_set.to_bytes();
    let decoded_seg = MaskSet::from_bytes(&seg_bytes).unwrap();
    assert!(decoded_seg == seg_set);
    assert_eq!(decoded_seg.to_bytes(), seg_bytes);
    assert_eq!(
        decoded_seg
            .plane(MaskClass::Subject, None)
            .unwrap()
            .data
            .as_ref(),
        &[0, 255, 128, 0]
    );
}
