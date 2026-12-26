//! Converts CVAT COCO instance segmentation and Label Studio JSON into R8 label grids.
use std::collections::BTreeMap;

use literaw_eval::Result;
use serde::Deserialize;
use serde_json::Value;

use super::{Grid, LabelImage, LabelSet, Plane, Subject, invalid};

pub(super) enum Region {
    Polygon(Vec<[f64; 2]>, u8),
    Coco(Counts, u8),
    Brush(Vec<u8>),
}

#[derive(Deserialize)]
#[serde(untagged)]
pub(super) enum Counts {
    Plain(Vec<usize>),
    Compressed(String),
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Segmentation {
    Polygons(Vec<Vec<f64>>),
    Mask { size: [usize; 2], counts: Counts },
}

#[derive(Deserialize)]
struct Coco {
    images: Vec<CocoImage>,
    categories: Vec<Category>,
    annotations: Vec<Annotation>,
}

#[derive(Deserialize)]
struct CocoImage {
    id: u64,
    file_name: String,
    width: usize,
    height: usize,
    #[serde(default)]
    attributes: BTreeMap<String, Value>,
}

#[derive(Deserialize)]
struct Category {
    id: u64,
    name: String,
}

#[derive(Deserialize)]
struct Annotation {
    image_id: u64,
    category_id: u64,
    segmentation: Segmentation,
    #[serde(default)]
    attributes: BTreeMap<String, Value>,
}

#[derive(Deserialize)]
struct StudioTask {
    data: StudioData,
    annotations: Vec<StudioAnnotation>,
}

#[derive(Deserialize)]
struct StudioData {
    image_id: Option<String>,
    image: Option<String>,
    width: Option<usize>,
    height: Option<usize>,
    #[serde(flatten)]
    subject: Subject,
}

#[derive(Deserialize)]
struct StudioAnnotation {
    #[serde(default)]
    was_cancelled: bool,
    result: Vec<StudioRegion>,
}

#[derive(Deserialize)]
struct StudioRegion {
    #[serde(rename = "type")]
    kind: String,
    original_width: Option<usize>,
    original_height: Option<usize>,
    #[serde(default)]
    image_rotation: f64,
    value: Value,
}

fn stem(path: &str) -> String {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    name.rsplit_once('.').map_or(name, |p| p.0).to_owned()
}

fn region(grid: &mut Grid, name: &str, region: Region) {
    let entry = grid
        .planes
        .entry(name.to_owned())
        .or_insert_with(|| Plane::Regions(Vec::new()));
    if let Plane::Regions(regions) = entry {
        regions.push(region);
    }
}

fn polygon(points: Vec<[f64; 2]>, [w, h]: [usize; 2], alpha: u8) -> Result<Region> {
    if points.len() < 3
        || points
            .iter()
            .any(|&[x, y]| !(0.0..=w as f64).contains(&x) || !(0.0..=h as f64).contains(&y))
    {
        return Err(invalid("polygon thiếu đỉnh hoặc nằm ngoài lưới nhãn"));
    }
    Ok(Region::Polygon(points, alpha))
}

fn alpha(value: Option<&Value>) -> Result<u8> {
    value.map_or(Ok(255), |v| {
        v.as_u64()
            .or_else(|| v.as_str()?.parse().ok())
            .and_then(|v| u8::try_from(v).ok())
            .ok_or_else(|| invalid("alpha phải là số R8"))
    })
}

fn cvat(text: &str) -> Result<LabelSet> {
    let Coco {
        images,
        categories,
        annotations,
    } = serde_json::from_str(text)?;
    let classes: BTreeMap<_, _> = categories.into_iter().map(|c| (c.id, c.name)).collect();
    let mut by_image: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for annotation in annotations {
        by_image
            .entry(annotation.image_id)
            .or_default()
            .push(annotation);
    }
    let mut output = Vec::new();
    for mut image in images {
        let mut labels = Grid {
            width: image.width,
            height: image.height,
            planes: BTreeMap::new(),
        };
        labels.area()?;
        let size = labels.dimensions();
        for ann in by_image.remove(&image.id).unwrap_or_default() {
            let class = classes
                .get(&ann.category_id)
                .ok_or_else(|| invalid("thiếu category COCO"))?;
            for key in [
                "person_id",
                "monk",
                "lighting",
                "gender",
                "age",
                "makeup",
                "cohort",
            ] {
                if let Some(value) = ann.attributes.get(key)
                    && image
                        .attributes
                        .insert(key.to_owned(), value.clone())
                        .is_some_and(|old| old != *value)
                {
                    return Err(invalid("metadata người không nhất quán trong ảnh CVAT"));
                }
            }
            let alpha = alpha(ann.attributes.get("alpha"))?;
            match ann.segmentation {
                Segmentation::Mask {
                    size: [h, w],
                    counts,
                } if [w, h] == size => {
                    region(&mut labels, class, Region::Coco(counts, alpha));
                }
                Segmentation::Polygons(shapes) if !shapes.is_empty() => {
                    for shape in shapes {
                        let pairs = shape.chunks_exact(2);
                        if !pairs.remainder().is_empty() {
                            return Err(invalid("polygon COCO thiếu một tọa độ"));
                        }
                        let points = pairs.map(|p| [p[0], p[1]]).collect();
                        region(&mut labels, class, polygon(points, size, alpha)?);
                    }
                }
                _ => return Err(invalid("COCO thiếu segmentation hoặc mask sai kích thước")),
            }
        }
        // CVAT stores user attributes as strings, including numeric Monk tags.
        if let Some(value) = image.attributes.get_mut("monk")
            && let Some(monk) = value.as_str().and_then(|v| v.parse::<u8>().ok())
        {
            *value = Value::from(monk);
        }
        output.push(LabelImage {
            image_id: stem(&image.file_name),
            subject: serde_json::from_value(serde_json::to_value(image.attributes)?)?,
            labels,
        });
    }
    if !by_image.is_empty() {
        return Err(invalid("annotation COCO trỏ tới ảnh không có trong export"));
    }
    Ok(LabelSet { images: output })
}

fn studio(text: &str) -> Result<LabelSet> {
    let tasks: Vec<StudioTask> = serde_json::from_str(text)?;
    let mut images = Vec::new();
    for task in tasks {
        let data = task.data;
        let image_id = data
            .image_id
            .or_else(|| data.image.as_deref().map(stem))
            .ok_or_else(|| invalid("thiếu ID ảnh Label Studio"))?;
        let annotation = task
            .annotations
            .into_iter()
            .find(|a| !a.was_cancelled)
            .ok_or_else(|| invalid("task Label Studio chưa được gán nhãn"))?;
        let regions: Vec<_> = annotation
            .result
            .into_iter()
            .filter(|r| matches!(r.kind.as_str(), "polygonlabels" | "brushlabels"))
            .collect();
        let first = regions.first();
        let w = data.width.or_else(|| first?.original_width);
        let h = data.height.or_else(|| first?.original_height);
        let (Some(w), Some(h)) = (w, h) else {
            return Err(invalid("thiếu kích thước ảnh Label Studio"));
        };
        let mut labels = Grid {
            width: w,
            height: h,
            planes: BTreeMap::new(),
        };
        labels.area()?;
        for r in regions {
            if r.image_rotation != 0.0
                || r.original_width != Some(w)
                || r.original_height != Some(h)
            {
                return Err(invalid("vùng Label Studio bị xoay hoặc sai kích thước"));
            }
            let names: Vec<String> = serde_json::from_value(r.value[&r.kind].clone())?;
            let [class] = &names[..] else {
                return Err(invalid("mỗi vùng Label Studio cần một lớp mask"));
            };
            let shape = if r.kind == "brushlabels" {
                Region::Brush(serde_json::from_value(r.value["rle"].clone())?)
            } else {
                let points: Vec<[f64; 2]> = serde_json::from_value(r.value["points"].clone())?;
                let pixels = points
                    .into_iter()
                    .map(|[x, y]| [x * w as f64 / 100.0, y * h as f64 / 100.0])
                    .collect();
                polygon(pixels, [w, h], alpha(r.value.get("alpha"))?)?
            };
            region(&mut labels, class, shape);
        }
        images.push(LabelImage {
            image_id,
            subject: data.subject,
            labels,
        });
    }
    Ok(LabelSet { images })
}

pub(super) fn read_labels(text: &str, format: &str) -> Result<LabelSet> {
    let labels = match format {
        "internal" => serde_json::from_str(text)?,
        "cvat" => cvat(text)?,
        "label-studio" => studio(text)?,
        _ => return Err(invalid("định dạng nhãn không hợp lệ")),
    };
    for label in &labels.images {
        let s = &label.subject;
        for (value, allowed) in [
            (
                &s.lighting,
                &[
                    "normal", "low", "backlit", "warm", "neon", "daylight", "studio", "other",
                ][..],
            ),
            (
                &s.gender,
                &["female", "male", "nonbinary", "other", "unknown"][..],
            ),
            (
                &s.age,
                &["under_18", "18-29", "30-44", "45-59", "60_plus", "unknown"][..],
            ),
            (
                &s.makeup,
                &["none", "light", "heavy", "bridal", "other", "unknown"][..],
            ),
        ] {
            if value.as_deref().is_some_and(|tag| !allowed.contains(&tag)) {
                return Err(invalid("giá trị lát cắt nằm ngoài danh mục tổng hợp"));
            }
        }
        if !["asian", "monk", "hard", "teeth", "public"].contains(&s.cohort.as_str()) {
            return Err(invalid("bộ eval không hợp lệ"));
        }
    }
    Ok(labels)
}

fn coco_counts(counts: &Counts) -> Result<Vec<usize>> {
    let encoded = match counts {
        Counts::Plain(values) => return Ok(values.clone()),
        Counts::Compressed(encoded) => encoded,
    };
    let mut result: Vec<i64> = Vec::new();
    let mut value = 0_i64;
    let mut shift = 0;
    for byte in encoded.bytes() {
        if !(48..=111).contains(&byte) || shift >= 35 {
            return Err(invalid("COCO RLE nén không hợp lệ"));
        }
        let word = byte - 48;
        value |= i64::from(word & 31) << shift;
        shift += 5;
        if word & 32 == 0 {
            if word & 16 != 0 {
                value -= 1_i64 << shift;
            }
            // COCO delta-encodes each run from the same parity two runs back,
            // starting with run index 3.
            if result.len() > 2 {
                value += result[result.len() - 2];
            }
            if !(0..=8192 * 8192).contains(&value) {
                return Err(invalid("COCO RLE chứa độ dài ngoài giới hạn"));
            }
            result.push(value);
            (value, shift) = (0, 0);
        }
    }
    if shift != 0 {
        return Err(invalid("COCO RLE bị cắt"));
    }
    Ok(result.into_iter().map(|v| v as usize).collect())
}

fn coco_mask(data: &mut [u8], [w, h]: [usize; 2], counts: &Counts, alpha: u8) -> Result<()> {
    let mut start = 0_usize;
    for (i, len) in coco_counts(counts)?.into_iter().enumerate() {
        let end = start
            .checked_add(len)
            .filter(|&end| end <= data.len())
            .ok_or_else(|| invalid("COCO RLE vượt kích thước mask"))?;
        if i % 2 == 1 {
            for index in start..end {
                let pixel = &mut data[(index % h) * w + index / h];
                *pixel = (*pixel).max(alpha);
            }
        }
        start = end;
    }
    if start != data.len() {
        return Err(invalid("COCO RLE chưa phủ hết lưới"));
    }
    Ok(())
}

fn brush(data: &mut [u8], encoded: &[u8]) -> Result<()> {
    // Label Studio brush format: big-endian bit fields, followed by literal
    // or repeated runs of RGBA bytes. The fourth byte is label alpha.
    let mut cursor = 0;
    let mut read = |count: usize| -> Result<usize> {
        let mut value = 0;
        for _ in 0..count {
            let byte = encoded
                .get(cursor / 8)
                .ok_or_else(|| invalid("RLE brush bị cắt"))?;
            value = (value << 1) | usize::from((byte >> (7 - cursor % 8)) & 1);
            cursor += 1;
        }
        Ok(value)
    };
    let len = read(32)?;
    let bits = read(5)? + 1;
    let widths = [read(4)? + 1, read(4)? + 1, read(4)? + 1, read(4)? + 1];
    if len != data.len() * 4 || bits != 8 {
        return Err(invalid("RLE brush phải chứa RGBA8 đúng kích thước"));
    }
    let mut start = 0;
    while start < len {
        let repeat = read(1)? != 0;
        let width = widths[read(2)?];
        let end = start + 1 + read(width)?;
        if end > len {
            return Err(invalid("RLE brush vượt kích thước mask"));
        }
        if repeat {
            let a = read(bits)? as u8;
            for i in ((start | 3)..end).step_by(4) {
                data[i / 4] = data[i / 4].max(a);
            }
        } else {
            for i in start..end {
                let a = read(bits)? as u8;
                if i % 4 == 3 {
                    data[i / 4] = data[i / 4].max(a);
                }
            }
        }
        start = end;
    }
    Ok(())
}

pub(super) fn rasterize(regions: &[Region], [w, h]: [usize; 2], area: usize) -> Result<Vec<u8>> {
    let mut data = vec![0; area];
    let mut crossings = Vec::new();
    for region in regions {
        match region {
            Region::Coco(counts, alpha) => coco_mask(&mut data, [w, h], counts, *alpha)?,
            Region::Brush(encoded) => brush(&mut data, encoded)?,
            Region::Polygon(points, alpha) => {
                for (row, dst) in data.chunks_exact_mut(w).enumerate() {
                    let y = row as f64 + 0.5;
                    crossings.clear();
                    for (&[x0, y0], &[x1, y1]) in points.iter().zip(points.iter().cycle().skip(1)) {
                        if (y0 > y) != (y1 > y) {
                            crossings.push(x0 + (y - y0) * (x1 - x0) / (y1 - y0));
                        }
                    }
                    crossings.sort_by(f64::total_cmp);
                    for span in crossings.chunks_exact(2) {
                        let left = (span[0] - 0.5).ceil() as usize;
                        let right = (span[1] - 0.5).ceil() as usize;
                        for pixel in &mut dst[left.min(w)..right.min(w)] {
                            *pixel = (*pixel).max(*alpha);
                        }
                    }
                }
            }
        }
    }
    Ok(data)
}
