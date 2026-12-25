//! Chấm điểm: ghép hộp, bucket IOD, NME 34 điểm (plan §5.3 bước 2).

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::Serialize;

use crate::hungarian::match_boxes;
use crate::model::{LabelFace, LabelSet, MIN_LABELED_IOD_PX, Nme34Map, PredFace, PredSet};
use crate::stats::{mean, percentile, sorted};
use crate::{EvalError, Result};

/// Ngưỡng IoU ghép hộp–GT (plan §5.3).
pub const MATCH_IOU: f64 = 0.5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bucket {
    /// IOD 12–20 px.
    Lt20,
    /// IOD 20–40 px.
    B20To40,
    /// IOD ≥ 40 px.
    Ge40,
}

/// NME của một mặt, chuẩn hóa theo IOD của GT (phân số, 0,035 = 3,5%).
#[derive(Debug, Clone, Copy)]
pub struct NmeFace {
    pub all: f64,
    pub eye: Option<f64>,
    pub lips: Option<f64>,
    pub iris: Option<f64>,
}

#[derive(Debug, Clone)]
pub struct FaceOutcome {
    pub bucket: Bucket,
    pub detected: bool,
    pub nme: Option<NmeFace>,
}

#[derive(Debug, Clone)]
pub struct Person {
    pub monk: u8,
    pub faces: Vec<FaceOutcome>,
}

#[derive(Debug, Clone, Default)]
pub struct Scored {
    pub persons: Vec<Person>,
    pub n_images: usize,
    pub n_negative_images: usize,
    pub false_positives_on_negative: usize,
    /// Dự đoán khớp một mặt GT được tính.
    pub true_positives: usize,
    /// Dự đoán không khớp GT nào trên ảnh có mặt.
    pub false_positives_other: usize,
}

fn dist(a: [f32; 2], b: [f32; 2]) -> f64 {
    f64::from(a[0] - b[0]).hypot(f64::from(a[1] - b[1]))
}

fn gt_iod_from_landmarks(f: &LabelFace) -> Option<f64> {
    let lm = f.landmarks.as_ref()?;
    let d = dist(*lm.get("iris_left")?, *lm.get("iris_right")?);
    (d > 0.0).then_some(d)
}

/// IOD (px) dùng để chia bucket. Không có landmark/`iod_px` → ước lượng 0,42·cạnh lớn của hộp.
fn bucket_iod(f: &LabelFace) -> f64 {
    gt_iod_from_landmarks(f)
        .or(f.iod_px.map(f64::from))
        .unwrap_or_else(|| 0.42 * f64::from(f.bbox[2].max(f.bbox[3])))
}

fn bucket_of(iod: f64) -> Bucket {
    if iod >= 40.0 {
        Bucket::Ge40
    } else if iod >= 20.0 {
        Bucket::B20To40
    } else {
        Bucket::Lt20
    }
}

fn region_mean(sum: f64, n: usize) -> Option<f64> {
    (n > 0).then(|| sum / n as f64)
}

fn nme_of(gt: &LabelFace, pred: &PredFace, map: &Nme34Map) -> Result<Option<NmeFace>> {
    let (Some(lm), Some(pl)) = (gt.landmarks.as_ref(), pred.landmarks.as_ref()) else {
        return Ok(None);
    };
    let Some(iod) = gt_iod_from_landmarks(gt) else {
        return Ok(None);
    };
    let mut acc = [(0.0f64, 0usize); 4]; // all, eye, lips, iris
    for (name, idx) in &map.0 {
        let Some(g) = lm.get(name) else { continue };
        let p = pl
            .get(*idx)
            .ok_or_else(|| EvalError::Invalid(format!("dự đoán thiếu điểm landmark #{idx}")))?;
        let e = dist(*p, *g) / iod;
        acc[0].0 += e;
        acc[0].1 += 1;
        let region = if name.starts_with("eye_") || name.starts_with("lid_") {
            Some(1)
        } else if name.starts_with("mouth_") || name.starts_with("lip_") {
            Some(2)
        } else if name.starts_with("iris_") {
            Some(3)
        } else {
            None
        };
        if let Some(r) = region {
            acc[r].0 += e;
            acc[r].1 += 1;
        }
    }
    Ok(region_mean(acc[0].0, acc[0].1).map(|all| NmeFace {
        all,
        eye: region_mean(acc[1].0, acc[1].1),
        lips: region_mean(acc[2].0, acc[2].1),
        iris: region_mean(acc[3].0, acc[3].1),
    }))
}

/// Chấm toàn bộ tập.
///
/// # Errors
/// Nhãn không hợp lệ, ảnh nhãn thiếu trong dự đoán, trùng `image_id`, một người có nhiều mức Monk,
/// bộ landmark nhãn khác `nme34`, dự đoán thiếu điểm.
pub fn score(labels: &LabelSet, preds: &PredSet, map: &Nme34Map) -> Result<Scored> {
    labels.validate()?;
    let by_id: HashMap<&str, &Vec<PredFace>> = preds
        .images
        .iter()
        .map(|i| (i.image_id.as_str(), &i.faces))
        .collect();
    let label_ids: HashSet<&str> = labels.images.iter().map(|i| i.image_id.as_str()).collect();
    if by_id.len() != preds.images.len() || label_ids.len() != labels.images.len() {
        return Err(EvalError::Invalid("trùng `image_id`".into()));
    }
    // Gõ sai tên hay thiếu điểm sẽ làm NME lệch mà không ai biết.
    let full = |lm: &BTreeMap<String, [f32; 2]>| {
        lm.len() == map.0.len() && map.0.iter().all(|(n, _)| lm.contains_key(n))
    };
    let mut faces = labels.images.iter().flat_map(|i| &i.faces);
    if faces.any(|f| f.landmarks.as_ref().is_some_and(|lm| !full(lm))) {
        return Err(EvalError::Invalid(
            "landmark nhãn không đúng bộ `nme34`".into(),
        ));
    }
    let mut persons: BTreeMap<&str, Person> = BTreeMap::new();
    let mut out = Scored {
        n_images: labels.images.len(),
        ..Scored::default()
    };
    for img in &labels.images {
        let pf = by_id
            .get(img.image_id.as_str())
            .ok_or_else(|| EvalError::Invalid("ảnh nhãn không có trong dự đoán".into()))?;
        if img.negative {
            out.n_negative_images += 1;
            out.false_positives_on_negative += pf.len();
            continue;
        }
        let gt_boxes: Vec<[f32; 4]> = img.faces.iter().map(|f| f.bbox).collect();
        let pr_boxes: Vec<[f32; 4]> = pf.iter().map(|f| f.bbox).collect();
        let pairs = match_boxes(&gt_boxes, &pr_boxes, MATCH_IOU);
        let matched: HashMap<usize, usize> = pairs.iter().copied().collect();
        let mut matched_preds = 0usize;
        for (gi, f) in img.faces.iter().enumerate() {
            let iod = bucket_iod(f);
            let bucket = bucket_of(iod);
            let yaw_excluded = bucket == Bucket::Ge40 && f.yaw_deg.is_some_and(|y| y.abs() > 60.0);
            let counted = iod >= f64::from(MIN_LABELED_IOD_PX) && !yaw_excluded;
            if matched.contains_key(&gi) {
                matched_preds += 1;
            }
            if !counted {
                continue;
            }
            let pred = matched.get(&gi).map(|&pi| &pf[pi]);
            let nme = match pred {
                Some(p) => nme_of(f, p, map)?,
                None => None,
            };
            if pred.is_some() {
                out.true_positives += 1;
            }
            let person = persons
                .entry(f.person_id.as_str())
                .or_insert_with(|| Person {
                    monk: f.monk,
                    faces: Vec::new(),
                });
            if person.monk != f.monk {
                return Err(EvalError::Invalid("một người có nhiều mức Monk".into()));
            }
            person.faces.push(FaceOutcome {
                bucket,
                detected: pred.is_some(),
                nme,
            });
        }
        out.false_positives_other += pf.len() - matched_preds;
    }
    out.persons = persons.into_values().collect();
    Ok(out)
}

/// Số liệu gộp của một tập mặt. Recall là phân số; NME tính theo % IOD.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Stats {
    pub n_faces: usize,
    pub recall_all: Option<f64>,
    pub recall_ge40: Option<f64>,
    pub recall_20_40: Option<f64>,
    pub recall_lt20: Option<f64>,
    pub n_nme_faces: usize,
    pub nme_mean_pct_iod: Option<f64>,
    pub nme_p95_pct_iod: Option<f64>,
    pub nme_eye_pct_iod: Option<f64>,
    pub nme_lips_pct_iod: Option<f64>,
    pub iris_err_pct_iod: Option<f64>,
}

fn recall(faces: &[&FaceOutcome], pick: impl Fn(&FaceOutcome) -> bool) -> Option<f64> {
    let sel: Vec<_> = faces.iter().filter(|f| pick(f)).collect();
    (!sel.is_empty()).then(|| sel.iter().filter(|f| f.detected).count() as f64 / sel.len() as f64)
}

/// Gộp số liệu của một danh sách mặt.
#[must_use]
pub fn aggregate(faces: &[&FaceOutcome]) -> Stats {
    let nmes: Vec<NmeFace> = faces.iter().filter_map(|f| f.nme).collect();
    let pct = |v: Vec<f64>| mean(&v).map(|m| m * 100.0);
    let all: Vec<f64> = nmes.iter().map(|n| n.all).collect();
    Stats {
        n_faces: faces.len(),
        recall_all: recall(faces, |_| true),
        recall_ge40: recall(faces, |f| f.bucket == Bucket::Ge40),
        recall_20_40: recall(faces, |f| f.bucket == Bucket::B20To40),
        recall_lt20: recall(faces, |f| f.bucket == Bucket::Lt20),
        n_nme_faces: nmes.len(),
        nme_p95_pct_iod: percentile(&sorted(&all), 0.95).map(|x| x * 100.0),
        nme_mean_pct_iod: pct(all),
        nme_eye_pct_iod: pct(nmes.iter().filter_map(|n| n.eye).collect()),
        nme_lips_pct_iod: pct(nmes.iter().filter_map(|n| n.lips).collect()),
        iris_err_pct_iod: pct(nmes.iter().filter_map(|n| n.iris).collect()),
    }
}
