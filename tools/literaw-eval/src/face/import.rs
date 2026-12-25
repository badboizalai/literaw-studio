//! Chuyển export của CVAT / Label Studio sang [`LabelSet`].
//!
//! - CVAT: định dạng JSON "COCO Keypoints 1.0": mỗi mặt đúng một annotation (skeleton tên điểm
//!   `nme34` nếu có landmark, ngược lại rectangle), thuộc tính `person_id`, `monk`, `yaw_deg`, `iod_px`.
//! - Label Studio: export JSON; `rectanglelabels` là hộp mặt, `keypointlabels` là điểm (gắn theo
//!   `parentID`, không có thì theo hộp nhỏ nhất chứa điểm), thuộc tính perRegion cùng tên như trên.
//!
//! Ảnh đã gán nhãn mà không có mặt nào được coi là negative.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::model::{LabelFace, LabelImage, LabelSet};
use crate::{EvalError, Result};

fn invalid(msg: &str) -> EvalError {
    EvalError::Invalid(msg.into())
}

fn list<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    v.get(key)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// Giá trị thuộc tính có thể là số, chuỗi số, hoặc mảng một phần tử (Label Studio).
fn scalar(v: &Value) -> Option<String> {
    match v {
        Value::Number(n) => Some(n.to_string()),
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        Value::Array(a) => a.first().and_then(scalar),
        _ => None,
    }
}

fn number(v: &Value) -> Option<f32> {
    scalar(v).and_then(|s| s.parse().ok())
}

fn file_stem(path: &str) -> String {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    name.rsplit_once('.').map_or(name, |p| p.0).to_owned()
}

fn face(
    attrs: &BTreeMap<String, Value>,
    bbox: [f32; 4],
    landmarks: BTreeMap<String, [f32; 2]>,
) -> Result<LabelFace> {
    let person_id = attrs
        .get("person_id")
        .and_then(scalar)
        .ok_or_else(|| invalid("mặt thiếu `person_id`"))?;
    let monk = attrs
        .get("monk")
        .and_then(scalar)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| invalid("mặt thiếu `monk` (số 1–10)"))?;
    Ok(LabelFace {
        person_id,
        monk,
        bbox,
        landmarks: (!landmarks.is_empty()).then_some(landmarks),
        iod_px: attrs.get("iod_px").and_then(number),
        yaw_deg: attrs.get("yaw_deg").and_then(number),
    })
}

fn image(image_id: String, faces: Vec<LabelFace>) -> LabelImage {
    LabelImage {
        image_id,
        negative: faces.is_empty(),
        faces,
    }
}

/// Đọc export CVAT "COCO Keypoints 1.0".
///
/// # Errors
/// JSON hỏng hoặc thiếu trường bắt buộc.
pub fn from_cvat_coco(text: &str) -> Result<LabelSet> {
    let v: Value = serde_json::from_str(text)?;
    if list(&v, "images").is_empty() {
        return Err(invalid("export CVAT không có `images`"));
    }
    let names: BTreeMap<u64, &[Value]> = list(&v, "categories")
        .iter()
        .filter_map(|c| Some((c.get("id")?.as_u64()?, list(c, "keypoints"))))
        .collect();
    let mut faces: BTreeMap<u64, Vec<LabelFace>> = BTreeMap::new();
    for a in list(&v, "annotations") {
        let img = a
            .get("image_id")
            .and_then(Value::as_u64)
            .ok_or_else(|| invalid("annotation thiếu `image_id`"))?;
        let b: Vec<f32> = list(a, "bbox").iter().filter_map(number).collect();
        let bbox: [f32; 4] = b
            .try_into()
            .map_err(|_| invalid("annotation thiếu `bbox` 4 số"))?;
        let cat = a.get("category_id").and_then(Value::as_u64);
        let cat_names = cat.and_then(|c| names.get(&c)).copied().unwrap_or(&[]);
        let mut lm = BTreeMap::new();
        for (name, p) in cat_names.iter().zip(list(a, "keypoints").chunks_exact(3)) {
            // v = 0 nghĩa là điểm không được gán.
            if let (Some(n), Some(x), Some(y), Some(vis)) =
                (name.as_str(), number(&p[0]), number(&p[1]), number(&p[2]))
                && vis > 0.0
            {
                lm.insert(n.to_owned(), [x, y]);
            }
        }
        let attrs = a
            .get("attributes")
            .and_then(Value::as_object)
            .map(|o| o.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
            .unwrap_or_default();
        faces.entry(img).or_default().push(face(&attrs, bbox, lm)?);
    }
    let images = list(&v, "images")
        .iter()
        .map(|i| {
            let id = i.get("id").and_then(Value::as_u64);
            let file = i.get("file_name").and_then(Value::as_str);
            match (id, file) {
                (Some(id), Some(f)) => {
                    Ok(image(file_stem(f), faces.remove(&id).unwrap_or_default()))
                }
                _ => Err(invalid("ảnh thiếu `id`/`file_name`")),
            }
        })
        .collect::<Result<Vec<_>>>()?;
    if !faces.is_empty() {
        return Err(invalid("annotation trỏ tới ảnh không tồn tại"));
    }
    Ok(LabelSet { images })
}

struct Region {
    id: String,
    bbox: [f32; 4],
    attrs: BTreeMap<String, Value>,
    landmarks: BTreeMap<String, [f32; 2]>,
}

/// Tọa độ Label Studio là % kích thước ảnh → pixel.
fn pixels(r: &Value, key: &str, size_key: &str) -> Result<f32> {
    let pct = r.get("value").and_then(|v| v.get(key)).and_then(number);
    let size = r.get(size_key).and_then(number);
    match (pct, size) {
        (Some(p), Some(s)) => Ok(p * s / 100.0),
        _ => Err(invalid("vùng Label Studio thiếu tọa độ/kích thước gốc")),
    }
}

fn label_studio_faces(results: &[Value]) -> Result<Vec<LabelFace>> {
    let kind = |r: &Value| {
        r.get("type")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned()
    };
    let id = |r: &Value| r.get("id").and_then(scalar).unwrap_or_default();
    let mut regions = Vec::new();
    for r in results.iter().filter(|r| kind(r) == "rectanglelabels") {
        regions.push(Region {
            id: id(r),
            bbox: [
                pixels(r, "x", "original_width")?,
                pixels(r, "y", "original_height")?,
                pixels(r, "width", "original_width")?,
                pixels(r, "height", "original_height")?,
            ],
            attrs: BTreeMap::new(),
            landmarks: BTreeMap::new(),
        });
    }
    for r in results {
        match kind(r).as_str() {
            "rectanglelabels" => {}
            "keypointlabels" => {
                let x = pixels(r, "x", "original_width")?;
                let y = pixels(r, "y", "original_height")?;
                let name = r
                    .get("value")
                    .and_then(|v| v.get("keypointlabels"))
                    .and_then(scalar)
                    .ok_or_else(|| invalid("keypoint thiếu nhãn"))?;
                let target = match r.get("parentID").and_then(scalar) {
                    Some(p) => regions.iter_mut().find(|g| g.id == p),
                    None => regions
                        .iter_mut()
                        .filter(|g| {
                            let [bx, by, w, h] = g.bbox;
                            (bx..=bx + w).contains(&x) && (by..=by + h).contains(&y)
                        })
                        .min_by(|a, b| (a.bbox[2] * a.bbox[3]).total_cmp(&(b.bbox[2] * b.bbox[3]))),
                };
                target
                    .ok_or_else(|| invalid("keypoint không thuộc hộp mặt nào"))?
                    .landmarks
                    .insert(name, [x, y]);
            }
            _ => {
                let (Some(name), Some(value)) = (
                    r.get("from_name").and_then(Value::as_str),
                    r.get("value").and_then(|v| {
                        v.get("number")
                            .or_else(|| v.get("choices"))
                            .or_else(|| v.get("text"))
                    }),
                ) else {
                    continue;
                };
                let rid = id(r);
                if let Some(g) = regions.iter_mut().find(|g| g.id == rid) {
                    g.attrs.insert(name.to_owned(), value.clone());
                }
            }
        }
    }
    regions
        .into_iter()
        .map(|g| face(&g.attrs, g.bbox, g.landmarks))
        .collect()
}

/// Đọc export JSON của Label Studio. Lấy annotation đầu tiên không bị hủy của mỗi task;
/// `image_id` = `data.image_id`, không có thì tên tệp (không đuôi) của `data.image`.
///
/// # Errors
/// JSON hỏng, task chưa gán nhãn, hoặc thiếu trường bắt buộc.
pub fn from_label_studio(text: &str) -> Result<LabelSet> {
    let tasks: Vec<Value> = serde_json::from_str(text)?;
    let images = tasks
        .iter()
        .map(|t| {
            let data = t.get("data");
            let image_id = data
                .and_then(|d| d.get("image_id"))
                .and_then(scalar)
                .or_else(|| {
                    data.and_then(|d| d.get("image"))
                        .and_then(Value::as_str)
                        .map(file_stem)
                })
                .ok_or_else(|| invalid("task thiếu `data.image_id`/`data.image`"))?;
            let ann = list(t, "annotations")
                .iter()
                .find(|a| a.get("was_cancelled") != Some(&Value::Bool(true)))
                .ok_or_else(|| invalid("có task chưa được gán nhãn"))?;
            Ok(image(image_id, label_studio_faces(list(ann, "result"))?))
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(LabelSet { images })
}
