// TC-UNIT-PARSE-005: raster polygon SDF (diện tích ±0,5%, AA đơn điệu, bất biến tỉ lệ IoU ≥ 0,99),
// plane cục bộ IOD_local ≤ 256, và kiểu MaskSet/MaskClass theo SPEC-M04.
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::expect_used
)]

use std::{collections::BTreeMap, f32::consts::PI, sync::Arc};

use literaw_ai::{
    face::{
        Affine2, AnalysisSpace, FaceId, LANDMARK_COUNT, Point3N, PointN,
        regions::{
            EYE_LEFT, EYE_RIGHT, IRIS_LEFT_CENTER, IRIS_LEFT_RING, IRIS_RIGHT_CENTER,
            IRIS_RIGHT_RING,
        },
    },
    parsing::{
        Capability, FaceMasks, LocalFacePlane, MaskClass, MaskPlane, MaskSet, MaskSource,
        PolygonRasterizer, PolygonStyle, SdfPolygonRasterizer, raster_face_parts,
    },
};

const OBJ: &str = include_str!("../../../tools/gen-landmark-regions/data/canonical_face_model.obj");

fn alpha_area(mask: &[u8]) -> f64 {
    mask.iter().map(|&v| f64::from(v) / 255.0).sum()
}

fn bilinear_sample(mask: &[u8], w: u32, h: u32, x: f32, y: f32) -> f32 {
    let gx = (x - 0.5).clamp(0.0, (w - 1) as f32);
    let gy = (y - 0.5).clamp(0.0, (h - 1) as f32);
    let x0 = gx.floor() as u32;
    let y0 = gy.floor() as u32;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let fx = gx - x0 as f32;
    let fy = gy - y0 as f32;
    let at = |ix: u32, iy: u32| f32::from(mask[(iy * w + ix) as usize]) / 255.0;
    let top = at(x0, y0) * (1.0 - fx) + at(x1, y0) * fx;
    let bot = at(x0, y1) * (1.0 - fx) + at(x1, y1) * fx;
    top * (1.0 - fy) + bot * fy
}

fn binary_iou(a: &[u8], b: &[u8]) -> f64 {
    assert_eq!(a.len(), b.len());
    let mut inter = 0u64;
    let mut union = 0u64;
    for (&x, &y) in a.iter().zip(b.iter()) {
        let xa = x >= 128;
        let yb = y >= 128;
        if xa && yb {
            inter += 1;
        }
        if xa || yb {
            union += 1;
        }
    }
    if union == 0 {
        1.0
    } else {
        inter as f64 / union as f64
    }
}

/// Dựng 478 landmark chuẩn hóa trong khung O từ canonical face model + mống mắt tổng hợp.
fn canonical_landmarks_norm() -> Box<[Point3N; LANDMARK_COUNT]> {
    let verts: Vec<[f32; 3]> = OBJ
        .lines()
        .filter_map(|l| l.strip_prefix("v "))
        .map(|l| {
            let mut n = l
                .split_whitespace()
                .map(|s| s.parse::<f32>().expect("obj float"));
            let x = n.next().expect("x");
            let y = -n.next().expect("y");
            let z = n.next().expect("z");
            [x, y, z]
        })
        .collect();
    assert_eq!(verts.len(), 468);

    let (mut min_x, mut max_x) = (f32::INFINITY, f32::NEG_INFINITY);
    let (mut min_y, mut max_y) = (f32::INFINITY, f32::NEG_INFINITY);
    for v in &verts {
        min_x = min_x.min(v[0]);
        max_x = max_x.max(v[0]);
        min_y = min_y.min(v[1]);
        max_y = max_y.max(v[1]);
    }
    let span = (max_x - min_x).max(max_y - min_y);
    let cx = 0.5 * (min_x + max_x);
    let cy = 0.5 * (min_y + max_y);

    let mut pts = vec![
        Point3N {
            x: 0.5,
            y: 0.5,
            z: 0.0
        };
        LANDMARK_COUNT
    ];
    // Đặt mặt ở giữa ảnh, chiếm ~40% chiều dài khung O.
    for (i, v) in verts.iter().enumerate() {
        pts[i] = Point3N {
            x: 0.5 + (v[0] - cx) / span * 0.4,
            y: 0.5 + (v[1] - cy) / span * 0.4,
            z: v[2] / span * 0.4,
        };
    }

    let place_iris = |pts: &mut [Point3N], eye: &[u16], center_idx: u16, ring: &[u16]| {
        let n = eye.len() as f32;
        let mx = eye.iter().map(|&i| pts[usize::from(i)].x).sum::<f32>() / n;
        let my = eye.iter().map(|&i| pts[usize::from(i)].y).sum::<f32>() / n;
        let eye_half_w = eye
            .iter()
            .map(|&i| (pts[usize::from(i)].x - mx).abs())
            .fold(0.0_f32, f32::max);
        let r = eye_half_w * 0.35;
        pts[usize::from(center_idx)] = Point3N {
            x: mx,
            y: my,
            z: 0.0,
        };
        let offsets = [[r, 0.0], [0.0, -r], [-r, 0.0], [0.0, r]];
        for (&idx, [ox, oy]) in ring.iter().zip(offsets.iter()) {
            pts[usize::from(idx)] = Point3N {
                x: mx + ox,
                y: my + oy,
                z: 0.0,
            };
        }
    };
    place_iris(&mut pts, EYE_LEFT, IRIS_LEFT_CENTER, IRIS_LEFT_RING);
    place_iris(&mut pts, EYE_RIGHT, IRIS_RIGHT_CENTER, IRIS_RIGHT_RING);

    pts.try_into().unwrap_or_else(|_| panic!("478 points"))
}

// TC-UNIT-PARSE-005
#[test]
fn sdf_area_matches_analytic_within_half_percent() {
    let rast = SdfPolygonRasterizer;
    let zero_style = PolygonStyle {
        dilate_iod: 0.0,
        feather_iod: 0.0,
    };

    // 1. Hình chữ nhật 100×60 → diện tích 6000
    let rect = [[40.0, 50.0], [140.0, 50.0], [140.0, 110.0], [40.0, 110.0]];
    let mask_ccw = rast.raster(&rect, &zero_style, 100.0, 200, 200);
    let area = alpha_area(&mask_ccw);
    let expected = 6000.0;
    assert!(
        ((area - expected) / expected).abs() <= 0.005,
        "rect area {area} vs {expected}"
    );

    // Đảo chiều đỉnh (CW vs CCW) phải cho kết quả giống hệt nhau.
    let mut rect_rev = rect;
    rect_rev.reverse();
    let reversed_mask = rast.raster(&rect_rev, &zero_style, 100.0, 200, 200);
    assert_eq!(
        mask_ccw, reversed_mask,
        "winding CW và CCW phải cho cùng mask"
    );

    // 2. Hình thoi xoay 45°: đường chéo 120 → diện tích 7200
    let diamond = [[100.0, 40.0], [160.0, 100.0], [100.0, 160.0], [40.0, 100.0]];
    let m_dia = rast.raster(&diamond, &zero_style, 100.0, 200, 200);
    let area_dia = alpha_area(&m_dia);
    let expected_dia = 7200.0;
    assert!(
        ((area_dia - expected_dia) / expected_dia).abs() <= 0.005,
        "diamond area {area_dia} vs {expected_dia}"
    );

    // 3. Tam giác vuông đáy 120, cao 80 → diện tích 4800
    let tri = [[30.0, 40.0], [150.0, 40.0], [30.0, 120.0]];
    let m_tri = rast.raster(&tri, &zero_style, 100.0, 200, 200);
    let area_tri = alpha_area(&m_tri);
    let expected_tri = 4800.0;
    assert!(
        ((area_tri - expected_tri) / expected_tri).abs() <= 0.005,
        "triangle area {area_tri} vs {expected_tri}"
    );

    // 4. Hình tròn bán kính 45 → diện tích π·45²
    let m_cir = rast.circle([100.0, 100.0], 45.0, 0.0, 200, 200);
    let area_cir = alpha_area(&m_cir);
    let expected_cir = f64::from(PI) * 45.0 * 45.0;
    assert!(
        ((area_cir - expected_cir) / expected_cir).abs() <= 0.005,
        "circle area {area_cir} vs {expected_cir}"
    );
}

// TC-UNIT-PARSE-005
#[test]
fn sdf_antialias_is_monotonic_with_distance() {
    let rast = SdfPolygonRasterizer;
    let style = PolygonStyle {
        dilate_iod: 0.05,  // +5 px khi iod = 100
        feather_iod: 0.08, // 8 px feather
    };
    let rect = [[40.0, 40.0], [120.0, 40.0], [120.0, 120.0], [40.0, 120.0]];
    let mask = rast.raster(&rect, &style, 100.0, 200, 160);

    // Quét dọc hàng y = 80 từ tâm (x = 80) ra ngoài biên phải (x = 180)
    let row: Vec<u8> = (80..180).map(|x| mask[80 * 200 + x]).collect();
    assert_eq!(row[0], 255, "tâm hình phải = 255");
    assert_eq!(*row.last().expect("row"), 0, "xa ngoài biên phải = 0");
    assert!(
        row.iter().any(|&v| v > 0 && v < 255),
        "phải có vùng chuyển tiếp AA"
    );
    for w in row.windows(2) {
        assert!(
            w[0] >= w[1],
            "AA phải đơn điệu giảm theo khoảng cách: {} -> {}",
            w[0],
            w[1]
        );
    }

    // Kiểm tra tương tự với circle
    let cir = rast.circle([100.0, 100.0], 40.0, 6.0, 200, 200);
    let radial: Vec<u8> = (100..180).map(|x| cir[100 * 200 + x]).collect();
    assert_eq!(radial[0], 255);
    assert_eq!(*radial.last().expect("radial"), 0);
    assert!(radial.iter().any(|&v| v > 0 && v < 255));
    for w in radial.windows(2) {
        assert!(
            w[0] >= w[1],
            "circle AA không đơn điệu: {} -> {}",
            w[0],
            w[1]
        );
    }
}

// TC-UNIT-PARSE-005
#[test]
fn sdf_is_scale_invariant_across_resolutions() {
    let rast = SdfPolygonRasterizer;
    let style = PolygonStyle {
        dilate_iod: 0.02,
        feather_iod: 0.015,
    };

    // Polygon hình mắt (không lồi nhẹ ở góc) định nghĩa theo đơn vị chuẩn hóa [0, 1]
    let poly_norm = [
        [0.20_f32, 0.50],
        [0.35, 0.36],
        [0.50, 0.33],
        [0.65, 0.36],
        [0.80, 0.50],
        [0.65, 0.62],
        [0.50, 0.65],
        [0.35, 0.62],
    ];

    let (w1, h1, iod1) = (256u32, 256u32, 128.0_f32);
    let (w2, h2, iod2) = (512u32, 512u32, 256.0_f32);

    let p1: Vec<[f32; 2]> = poly_norm
        .iter()
        .map(|&[x, y]| [x * w1 as f32, y * h1 as f32])
        .collect();
    let p2: Vec<[f32; 2]> = poly_norm
        .iter()
        .map(|&[x, y]| [x * w2 as f32, y * h2 as f32])
        .collect();

    let m1 = rast.raster(&p1, &style, iod1, w1, h1);
    let m2 = rast.raster(&p2, &style, iod2, w2, h2);

    // Resample m2 về lưới (w1, h1)
    let mut m2_resampled = vec![0u8; (w1 * h1) as usize];
    for y in 0..h1 {
        for x in 0..w1 {
            let sx = (x as f32 + 0.5) * (w2 as f32 / w1 as f32);
            let sy = (y as f32 + 0.5) * (h2 as f32 / h1 as f32);
            let v = bilinear_sample(&m2, w2, h2, sx, sy);
            m2_resampled[(y * w1 + x) as usize] = (v * 255.0).round() as u8;
        }
    }

    let iou = binary_iou(&m1, &m2_resampled);
    assert!(
        iou >= 0.99,
        "bất biến tỉ lệ phải đạt IoU ≥ 0,99, thực tế {iou:.4}"
    );
}

#[test]
fn local_face_plane_caps_iod_at_256_and_maps_roundtrip() {
    let lm = canonical_landmarks_norm();

    // Ảnh 61MP: mặt lớn có IOD gốc > 1000 px → IOD cục bộ phải bị chặn ở 256 px
    let space_61mp = AnalysisSpace {
        width_px_full: 9504,
        height_px_full: 6336,
        orientation: 1,
        lens_profile_hash: [0u8; 32],
    };
    let grid_hi = LocalFacePlane::from_landmarks(&lm, &space_61mp).expect("valid face plane");
    assert!(
        grid_hi.iod_local_px <= 256.0 + 1e-3,
        "IOD_local phải ≤ 256, nhận {}",
        grid_hi.iod_local_px
    );
    assert!(
        (grid_hi.iod_local_px - 256.0).abs() <= 1e-2,
        "mặt lớn phải được thu về IOD_local = 256, nhận {}",
        grid_hi.iod_local_px
    );

    // Kiểm tra affine local ↔ analysis round-trip
    let p_norm = lm[usize::from(IRIS_LEFT_CENTER)].xy();
    let p_local = grid_hi.analysis_to_local(p_norm);
    let back = grid_hi.to_analysis.apply(PointN {
        x: p_local[0],
        y: p_local[1],
    });
    assert!((back.x - p_norm.x).abs() < 1e-5);
    assert!((back.y - p_norm.y).abs() < 1e-5);

    // Ảnh nhỏ: IOD gốc < 256 → không phóng to quá 1×
    let space_small = AnalysisSpace {
        width_px_full: 1000,
        height_px_full: 1000,
        orientation: 1,
        lens_profile_hash: [0u8; 32],
    };
    let grid_lo = LocalFacePlane::from_landmarks(&lm, &space_small).expect("valid face plane");
    assert!(grid_lo.iod_local_px < 256.0);
    assert!((grid_lo.scale - 1.0).abs() < 1e-6);
}

#[test]
fn raster_face_parts_invariants() {
    let lm = canonical_landmarks_norm();
    let space = AnalysisSpace {
        width_px_full: 2000,
        height_px_full: 2000,
        orientation: 1,
        lens_profile_hash: [0u8; 32],
    };
    let planes = raster_face_parts(&lm, &space, 0.92).expect("raster face parts");

    let expected_classes = [
        MaskClass::EyeL,
        MaskClass::EyeR,
        MaskClass::IrisL,
        MaskClass::IrisR,
        MaskClass::BrowL,
        MaskClass::BrowR,
        MaskClass::LipUpper,
        MaskClass::LipLower,
        MaskClass::MouthInner,
        MaskClass::UnderEyeL,
        MaskClass::UnderEyeR,
        MaskClass::Nostrils,
        MaskClass::Protect,
    ];
    for c in expected_classes {
        let p = planes.get(&c).unwrap_or_else(|| panic!("thiếu lớp {c:?}"));
        assert_eq!(p.source, MaskSource::Polygon);
        assert!(!p.low_confidence);
        assert!(
            p.data.iter().any(|&v| v > 0),
            "lớp {c:?} không được rỗng trên canonical face"
        );
    }

    // iris ∩ eye → mọi pixel iris ≤ eye
    for (iris, eye) in [
        (MaskClass::IrisL, MaskClass::EyeL),
        (MaskClass::IrisR, MaskClass::EyeR),
    ] {
        let pi = &planes[&iris];
        let pe = &planes[&eye];
        assert_eq!((pi.w, pi.h), (pe.w, pe.h));
        assert!(
            pi.data.iter().zip(pe.data.iter()).all(|(&i, &e)| i <= e),
            "{iris:?} không được vượt {eye:?}"
        );
    }

    // protect phải phủ ít nhất eye, brow, mouth_inner, nostrils
    let protect = &planes[&MaskClass::Protect];
    for c in [
        MaskClass::EyeL,
        MaskClass::EyeR,
        MaskClass::BrowL,
        MaskClass::BrowR,
        MaskClass::MouthInner,
        MaskClass::Nostrils,
    ] {
        let p = &planes[&c];
        assert!(
            protect
                .data
                .iter()
                .zip(p.data.iter())
                .all(|(&pr, &v)| pr >= v),
            "protect phải ≥ {c:?} tại mọi pixel"
        );
    }
}

#[test]
fn maskset_derived_planes_and_metadata() {
    let lm = canonical_landmarks_norm();
    let space = AnalysisSpace {
        width_px_full: 2000,
        height_px_full: 2000,
        orientation: 1,
        lens_profile_hash: [0u8; 32],
    };
    let planes = raster_face_parts(&lm, &space, 0.92).expect("raster face parts");

    let face_id = FaceId(42);
    let mut global = BTreeMap::new();
    let id_affine = Affine2 {
        m: [[0.25, 0.0, 0.0], [0.0, 0.25, 0.0]],
    };
    global.insert(
        MaskClass::FaceSkin,
        MaskPlane {
            w: 4,
            h: 4,
            to_analysis: id_affine,
            data: Arc::from(vec![100u8; 16]),
            confidence: 0.9,
            low_confidence: false,
            source: MaskSource::Multiclass,
        },
    );
    global.insert(
        MaskClass::BodySkin,
        MaskPlane {
            w: 4,
            h: 4,
            to_analysis: id_affine,
            data: Arc::from(vec![200u8; 16]),
            confidence: 0.8,
            low_confidence: false,
            source: MaskSource::Multiclass,
        },
    );

    let set = MaskSet {
        capability: Capability::Full,
        faceset_hash: [7u8; 32],
        mask_w: 4,
        mask_h: 4,
        global,
        faces: vec![FaceMasks { face_id, planes }],
        face_owner: None,
        models: vec!["mediapipe-selfie-multiclass-256@1.0.0".to_owned()],
        impl_version: 1,
    };

    let skin_all = set.plane(MaskClass::SkinAll, None).expect("skin_all");
    assert!(skin_all.data.iter().all(|&v| v == 200));

    let sclera_l = set
        .plane(MaskClass::ScleraL, Some(&face_id))
        .expect("sclera_l");
    let eye_l = set.plane(MaskClass::EyeL, Some(&face_id)).expect("eye_l");
    let iris_l = set.plane(MaskClass::IrisL, Some(&face_id)).expect("iris_l");
    for i in 0..sclera_l.data.len() {
        assert_eq!(
            sclera_l.data[i],
            eye_l.data[i].saturating_sub(iris_l.data[i])
        );
    }
    assert!(sclera_l.data.iter().any(|&v| v > 0));

    assert!(MaskClass::SkinAll.is_derived());
    assert!(MaskClass::ScleraL.is_derived());
    assert!(MaskClass::ScleraR.is_derived());
    assert!(MaskClass::Protect.is_derived());
    assert!(!MaskClass::FaceSkin.is_derived());
    assert!(MaskClass::FaceSkin.is_per_face());
    assert!(MaskClass::EyeL.is_per_face());
    assert!(!MaskClass::Hair.is_per_face());
    assert!(!MaskClass::SkinAll.is_per_face());
    assert!(Capability::None < Capability::Basic);
    assert!(Capability::Basic < Capability::Reduced);
    assert!(Capability::Reduced < Capability::Full);
}
