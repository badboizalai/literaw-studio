//! TC-UNIT-FACE-007: metric trên dữ liệu tổng hợp có đáp án biết trước.

#![allow(clippy::unwrap_used, clippy::float_cmp)]

use std::collections::BTreeMap;

use literaw_eval::hungarian::match_boxes;
use literaw_eval::model::{
    LabelFace, LabelImage, LabelSet, Nme34Map, PredFace, PredImage, PredSet,
};
use literaw_eval::report::{evaluate, to_markdown};
use literaw_eval::score::score;
use literaw_eval::{import, stats::percentile};

const REGIONS: &str = include_str!("../../../testdata/face/regions.json");
const BOX: [f32; 4] = [0.0, 0.0, 200.0, 200.0];

fn map() -> Nme34Map {
    Nme34Map::from_regions_json(REGIONS).unwrap()
}

/// Mặt GT: mọi điểm tại (50, 50), hai mống mắt cách nhau đúng `iod`.
fn gt(person: &str, monk: u8, iod: f32) -> LabelFace {
    let mut lm: BTreeMap<String, [f32; 2]> = map()
        .0
        .iter()
        .map(|(n, _)| (n.clone(), [50.0, 50.0]))
        .collect();
    lm.insert("iris_left".into(), [50.0 + iod, 50.0]);
    LabelFace {
        person_id: person.into(),
        monk,
        bbox: BOX,
        landmarks: Some(lm),
        iod_px: None,
        yaw_deg: None,
    }
}

/// Dự đoán lệch mọi điểm `dy` px theo trục y.
fn pred(face: &LabelFace, dy: f32) -> PredFace {
    let mut pts = vec![[0.0f32, 0.0]; 478];
    let lm = face.landmarks.as_ref().unwrap();
    for (name, idx) in &map().0 {
        pts[*idx] = [lm[name][0], lm[name][1] + dy];
    }
    PredFace {
        bbox: face.bbox,
        landmarks: Some(pts),
    }
}

/// `n` người mỗi nhóm; `missed[g]` người đầu của nhóm `g` không được phát hiện.
fn dataset(n: usize, missed: [usize; 4]) -> (LabelSet, PredSet) {
    let (mut l, mut p) = (LabelSet::default(), PredSet::default());
    for (g, monk) in [2u8, 4, 6, 9].into_iter().enumerate() {
        for i in 0..n {
            let id = format!("g{g}p{i}");
            let face = gt(&id, monk, 100.0);
            let faces = if i < missed[g] {
                vec![]
            } else {
                vec![pred(&face, 1.5)]
            };
            p.images.push(PredImage {
                image_id: id.clone(),
                faces,
            });
            l.images.push(LabelImage {
                image_id: id,
                negative: false,
                faces: vec![face],
            });
        }
    }
    (l, p)
}

#[test]
fn tc_unit_face_007_nme_recall_and_gate_match_known_answers() {
    // TC-UNIT-FACE-007: lệch 1,5 px / IOD 100 px = 1,5% IOD ở mọi vùng.
    let (l, p) = dataset(30, [0; 4]);
    let r = evaluate(&score(&l, &p, &map()).unwrap(), 7, 50);
    let o = &r.overall;
    for v in [
        o.nme_mean_pct_iod,
        o.nme_p95_pct_iod,
        o.nme_eye_pct_iod,
        o.nme_lips_pct_iod,
    ] {
        assert!((v.unwrap() - 1.5).abs() < 1e-4, "{v:?}");
    }
    assert_eq!(o.recall_ge40, Some(1.0));
    assert_eq!(r.precision, Some(1.0));
    assert_eq!(r.gate.verdict, "pass");
}

#[test]
fn tc_unit_face_007_bias_gate_fails_on_recall_spread() {
    // TC-UNIT-FACE-007: 3/30 bỏ sót ở một nhóm = chênh 10 điểm %.
    let (l, p) = dataset(30, [0, 0, 0, 3]);
    let r = evaluate(&score(&l, &p, &map()).unwrap(), 7, 200);
    assert!((r.gate.recall_spread_pts.unwrap() - 10.0).abs() < 1e-9);
    assert_eq!(r.gate.verdict, "fail");
    let g = &r.groups[3];
    let ci = g.recall_all_ci95.as_ref().unwrap();
    assert!(ci.lo < 0.9 && 0.9 < ci.hi && ci.hi <= 1.0, "{ci:?}");
    assert!(to_markdown(&r).contains("CHẶN RELEASE"));
}

#[test]
fn tc_unit_face_007_small_group_is_not_a_silent_pass() {
    // TC-UNIT-FACE-007
    let (l, p) = dataset(29, [0; 4]);
    let r = evaluate(&score(&l, &p, &map()).unwrap(), 7, 20);
    assert_eq!(r.gate.verdict, "insufficient_data");
    assert!(r.groups.iter().all(|g| g.status == "insufficient_data"));
    // Báo cáo không lộ định danh ảnh/người.
    let out = serde_json::to_string(&r).unwrap() + &to_markdown(&r);
    assert!(!out.contains("g0p0"));
}

#[test]
fn tc_unit_face_007_buckets_negatives_and_bad_input() {
    // TC-UNIT-FACE-007
    let face = gt("a", 2, 30.0);
    let mut profile = gt("b", 2, 80.0);
    profile.yaw_deg = Some(70.0);
    profile.bbox = [300.0, 0.0, 200.0, 200.0];
    let l = LabelSet {
        images: vec![
            LabelImage {
                image_id: "i".into(),
                negative: false,
                faces: vec![face.clone(), profile],
            },
            LabelImage {
                image_id: "n".into(),
                negative: true,
                faces: vec![],
            },
        ],
    };
    let p = PredSet {
        images: vec![
            PredImage {
                image_id: "i".into(),
                faces: vec![],
            },
            PredImage {
                image_id: "n".into(),
                faces: vec![pred(&face, 0.0)],
            },
        ],
    };
    let r = evaluate(&score(&l, &p, &map()).unwrap(), 1, 10);
    assert_eq!(r.overall.n_faces, 1, "yaw > 60° bị loại khỏi IOD >= 40");
    assert_eq!(r.overall.recall_20_40, Some(0.0));
    assert_eq!(r.false_positives_per_100_negative, Some(100.0));

    let mut typo = l.clone();
    let lm = typo.images[0].faces[0].landmarks.as_mut().unwrap();
    let pt = lm.remove("chin").unwrap();
    lm.insert("chinn".into(), pt);
    assert!(score(&typo, &p, &map()).is_err());
    let mut dup = p.clone();
    dup.images.push(p.images[0].clone());
    assert!(score(&l, &dup, &map()).is_err());
}

#[test]
fn tc_unit_face_007_matching_is_optimal_and_percentile_nearest_rank() {
    // TC-UNIT-FACE-007: ghép tham lam (gt0 lấy pred0) sẽ bỏ gt1.
    let gts = [[0.0, 0.0, 10.0, 10.0], [3.0, 0.0, 10.0, 10.0]];
    let preds = [[1.0, 0.0, 10.0, 10.0], [-2.0, 0.0, 10.0, 10.0]];
    let mut m = match_boxes(&gts, &preds, 0.5);
    m.sort_unstable();
    assert_eq!(m, vec![(0, 1), (1, 0)]);
    assert_eq!(match_boxes(&gts, &preds[..1], 0.5).len(), 1);
    let v: Vec<f64> = (1..=20).map(f64::from).collect();
    assert_eq!(percentile(&v, 0.95), Some(19.0));
}

#[test]
fn tc_unit_face_007_cvat_and_label_studio_exports() {
    // TC-UNIT-FACE-007: cùng một nhãn từ hai công cụ → cùng `LabelSet`.
    let cvat = r#"{"images":[{"id":1,"file_name":"set/a1.jpg"},{"id":2,"file_name":"n1.jpg"}],
      "categories":[{"id":1,"name":"face","keypoints":["iris_left","iris_right","chin"]}],
      "annotations":[{"image_id":1,"category_id":1,"bbox":[10,20,100,50],
        "keypoints":[60,30,2,40,30,2,0,0,0],"attributes":{"person_id":"p1","monk":"4"}}]}"#;
    let ls = r#"[{"data":{"image":"/data/upload/a1.jpg"},"annotations":[{"result":[
        {"id":"r","type":"rectanglelabels","original_width":1000,"original_height":100,
         "value":{"x":1,"y":20,"width":10,"height":50}},
        {"id":"k1","type":"keypointlabels","parentID":"r","original_width":1000,"original_height":100,
         "value":{"x":6,"y":30,"keypointlabels":["iris_left"]}},
        {"id":"k2","type":"keypointlabels","original_width":1000,"original_height":100,
         "value":{"x":4,"y":30,"keypointlabels":["iris_right"]}},
        {"id":"r","type":"textarea","from_name":"person_id","value":{"text":["p1"]}},
        {"id":"r","type":"choices","from_name":"monk","value":{"choices":["4"]}}
      ]}]},
      {"data":{"image_id":"n1"},"annotations":[{"result":[]}]}]"#;
    for set in [
        import::from_cvat_coco(cvat).unwrap(),
        import::from_label_studio(ls).unwrap(),
    ] {
        let a = &set.images[0];
        assert_eq!((a.image_id.as_str(), a.negative), ("a1", false));
        let f = &a.faces[0];
        assert_eq!((f.person_id.as_str(), f.monk), ("p1", 4));
        assert_eq!(f.bbox, [10.0, 20.0, 100.0, 50.0]);
        let lm = f.landmarks.as_ref().unwrap();
        assert_eq!(lm.len(), 2);
        assert_eq!(lm["iris_left"], [60.0, 30.0]);
        assert!(set.images[1].negative);
    }
    assert!(import::from_label_studio(r#"[{"data":{"image_id":"x"},"annotations":[]}]"#).is_err());
}
