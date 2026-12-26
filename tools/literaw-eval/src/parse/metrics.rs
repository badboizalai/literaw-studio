use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use literaw_eval::{Result, stats::mean};

use super::{Capability, Grid, invalid};

pub(super) const PARTS: [&str; 5] = ["eyes", "iris", "brows", "lips", "mouth_inner"];
pub(super) const CORE: [&str; 9] = [
    "face_skin",
    "skin_all",
    "eyes",
    "iris",
    "brows",
    "lips",
    "mouth_inner",
    "teeth",
    "nostrils",
];
pub(super) const REDUCED: [&str; 3] = ["body_skin", "neck", "person"];
pub(super) const FULL: [&str; 3] = ["hair", "clothes", "others"];

const SIDE_CLASSES: [&str; 8] = [
    "eye_l",
    "eye_r",
    "iris_l",
    "iris_r",
    "brow_l",
    "brow_r",
    "lip_upper",
    "lip_lower",
];

pub(super) type Scores = BTreeMap<String, f64>;

fn key(class: &str, metric: &str) -> String {
    format!("{class}.{metric}")
}

pub(super) fn iou_key(class: &str) -> String {
    key(class, "iou")
}

fn divide(n: u64, d: u64) -> Option<f64> {
    (d != 0).then(|| n as f64 / d as f64)
}

pub(super) fn canonical(class: &str) -> &str {
    match class {
        "accessories" => "others",
        "eye" => "eyes",
        "brow" => "brows",
        "upper_lip" => "lip_upper",
        "lower_lip" => "lip_lower",
        "hair_foreground" => "hair_fg",
        "hair_background" => "hair_bg",
        other => other,
    }
}

fn sources(class: &str) -> &[&str] {
    match class {
        "skin_all" => &["face_skin", "body_skin", "neck"],
        "body_skin" => &["body_skin", "neck"],
        "eyes" => &["eye_l", "eye_r"],
        "iris" => &["iris_l", "iris_r"],
        "brows" => &["brow_l", "brow_r"],
        "lips" => &["lip_upper", "lip_lower"],
        _ => &[],
    }
}

fn plane(grid: &Grid, class: &str, base: &Path) -> Result<Option<Vec<u8>>> {
    let mut combined: Option<Vec<u8>> = None;
    let inputs = grid.planes.keys().filter(|name| {
        let name = canonical(name);
        name == class || sources(class).contains(&name)
    });
    for name in inputs {
        if let Some(data) = grid.read_plane(name, base)? {
            if let Some(existing) = &mut combined {
                for (a, b) in existing.iter_mut().zip(data) {
                    *a = (*a).max(b);
                }
            } else {
                combined = Some(data);
            }
        }
    }
    Ok(combined)
}

fn hair_truth(grid: &Grid, base: &Path) -> Result<Option<Vec<u8>>> {
    let fg = plane(grid, "hair_fg", base)?;
    let bg = plane(grid, "hair_bg", base)?;
    let unknown = plane(grid, "hair_unknown", base)?;
    if fg.is_none() && bg.is_none() && unknown.is_none() {
        return plane(grid, "hair", base);
    }
    let alpha = plane(grid, "hair_alpha", base)?;
    let at = |values: &Option<Vec<u8>>, i| values.as_ref().map_or(0, |v| v[i]);
    let area = grid.area()?;
    let mut hair = Vec::with_capacity(area);
    for i in 0..area {
        let fg = at(&fg, i) >= 128;
        let bg = at(&bg, i) >= 128;
        let unknown = at(&unknown, i) >= 128;
        if u8::from(fg) + u8::from(bg) + u8::from(unknown) > 1 || (unknown && alpha.is_none()) {
            return Err(invalid(
                "trimap tóc chồng vùng hoặc thiếu alpha vùng unknown",
            ));
        }
        hair.push(if fg {
            255
        } else if unknown {
            at(&alpha, i)
        } else {
            0
        });
    }
    Ok(Some(hair))
}

fn resample(label: Vec<u8>, [w, h]: [usize; 2], [out_w, out_h]: [usize; 2]) -> Vec<u8> {
    if [w, h] == [out_w, out_h] {
        return label;
    }
    // Nearest source pixel at the center of each target pixel.
    let mut data = Vec::with_capacity(out_w * out_h);
    for y in 0..out_h {
        let row = ((2 * y + 1) * h / (2 * out_h)) * w;
        for x in 0..out_w {
            data.push(label[row + (2 * x + 1) * w / (2 * out_w)]);
        }
    }
    data
}

fn boundaries(data: &[u8], [w, h]: [usize; 2]) -> Vec<bool> {
    data.iter()
        .enumerate()
        .map(|(i, &v)| {
            let (x, y) = (i % w, i / w);
            v >= 128
                && (x == 0
                    || x + 1 == w
                    || y == 0
                    || y + 1 == h
                    || [i - 1, i + 1, i - w, i + w]
                        .into_iter()
                        .any(|n| data[n] < 128))
        })
        .collect()
}

fn boundary_match(from: &[bool], to: &[bool], [w, h]: [usize; 2], tolerance: isize) -> (u64, u64) {
    let offsets: Vec<_> = (-tolerance..=tolerance)
        .flat_map(|y| (-tolerance..=tolerance).map(move |x| (x, y)))
        .filter(|&(x, y)| x * x + y * y <= tolerance * tolerance)
        .collect();
    let mut matched = 0;
    let mut count = 0;
    for (i, &present) in from.iter().enumerate() {
        if present {
            count += 1;
            let (x, y) = (i % w, i / w);
            matched += u64::from(offsets.iter().any(|&(dx, dy)| {
                x.checked_add_signed(dx)
                    .zip(y.checked_add_signed(dy))
                    .is_some_and(|(nx, ny)| nx < w && ny < h && to[ny * w + nx])
            }));
        }
    }
    (matched, count)
}

fn boundary_f(pred: &[u8], gt: &[u8], size: [usize; 2], tolerance: isize) -> Option<f64> {
    let pred = boundaries(pred, size);
    let gt = boundaries(gt, size);
    let (p_match, p_total) = boundary_match(&pred, &gt, size, tolerance);
    let (g_match, g_total) = boundary_match(&gt, &pred, size, tolerance);
    if p_total == 0 && g_total == 0 {
        return None;
    }
    let precision = divide(p_match, p_total).unwrap_or(0.0);
    let recall = divide(g_match, g_total).unwrap_or(0.0);
    let sum = precision + recall;
    Some(if sum > 0.0 {
        2.0 * precision * recall / sum
    } else {
        0.0
    })
}

fn measure(
    scores: &mut Scores,
    class: &str,
    pred: &[u8],
    gt: &[u8],
    size: [usize; 2],
    tolerance: isize,
) {
    let (mut intersection, mut union, mut soft_intersection, mut soft_union) = (0, 0, 0, 0);
    for (&p, &g) in pred.iter().zip(gt) {
        intersection += u64::from(p >= 128 && g >= 128);
        union += u64::from(p >= 128 || g >= 128);
        soft_intersection += u64::from(p.min(g));
        soft_union += u64::from(p.max(g));
    }
    for (metric, value) in [
        ("iou", divide(intersection, union)),
        ("soft_iou", divide(soft_intersection, soft_union)),
        ("boundary_f", boundary_f(pred, gt, size, tolerance)),
    ] {
        if let Some(value) = value {
            scores.insert(key(class, metric), value);
        }
    }
}

pub(super) fn score(
    label: &Grid,
    pred: &Grid,
    [label_base, pred_base]: [&Path; 2],
    capability: Capability,
    tolerance: isize,
) -> Result<Scores> {
    let mut classes: BTreeSet<_> = CORE.into_iter().chain(SIDE_CLASSES).collect();
    if capability != Capability::Basic {
        classes.extend(REDUCED);
    }
    if capability == Capability::Full {
        classes.extend(FULL);
    }
    let area = pred.area()?;
    let empty = vec![0; area];
    let mut scores = Scores::new();
    let mut protect = vec![false; area];
    let mut face_skin = None;
    for class in classes {
        let gt = if class == "hair" {
            hair_truth(label, label_base)?
        } else {
            plane(label, class, label_base)?
        };
        // A union-only annotation cannot evaluate the individual sides.
        let union_only = ["eyes", "iris", "brows", "lips"].into_iter().any(|group| {
            sources(group).contains(&class)
                && label.planes.keys().any(|name| canonical(name) == group)
                && !label
                    .planes
                    .keys()
                    .any(|name| sources(group).contains(&canonical(name)))
        });
        if union_only {
            continue;
        }
        if class == "person" && gt.is_none() {
            continue;
        }
        let estimate = plane(pred, class, pred_base)?;
        if gt.is_none() && estimate.is_none() {
            continue;
        }
        let gt = gt.map(|data| resample(data, label.dimensions(), pred.dimensions()));
        let truth = gt.as_deref().unwrap_or(&empty);
        let predicted = estimate.as_deref().unwrap_or(&empty);
        measure(
            &mut scores,
            class,
            predicted,
            truth,
            pred.dimensions(),
            tolerance,
        );
        if ["eyes", "brows", "lips"].contains(&class) {
            for (p, &g) in protect.iter_mut().zip(truth) {
                *p |= g >= 128;
            }
        }
        if class == "face_skin" {
            face_skin = estimate;
        }
    }
    let parts: Vec<_> = PARTS
        .iter()
        .filter_map(|class| scores.get(&iou_key(class)).copied())
        .collect();
    if let Some(value) = mean(&parts) {
        scores.insert("parts_miou".into(), value);
    }
    let mut total = 0;
    let mut leaked = 0;
    for (protected, &v) in protect.iter().zip(face_skin.as_deref().unwrap_or(&empty)) {
        if *protected {
            total += 1;
            leaked += u64::from(v >= 128);
        }
    }
    if let Some(value) = divide(leaked, total) {
        scores.insert("leakage".into(), value);
    }
    Ok(scores)
}
