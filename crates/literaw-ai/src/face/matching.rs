//! Face reference matching (SPEC-P13 REQ-P13-29).

use std::collections::HashSet;

use super::{FaceId, FaceSet, RectN};

/// Rebinds references in input order. Exact IDs take precedence across the batch.
/// Other references claim the remaining face with the greatest IoU at or above
/// `min_iou` (0.5 for sidecars), with detector confidence breaking ties.
/// An unmatched reference returns `None` so the caller can leave it unbound.
/// All boxes must be expressed in the same normalized frame.
#[must_use]
pub fn match_faces(
    old: &[(FaceId, RectN)],
    new: &FaceSet,
    min_iou: f32,
) -> Vec<(FaceId, Option<FaceId>)> {
    let ids: HashSet<_> = new.faces.iter().map(|face| face.face_id).collect();
    let mut taken: HashSet<_> = old
        .iter()
        .filter_map(|(id, _)| ids.contains(id).then_some(*id))
        .collect();
    old.iter()
        .map(|&(id, bbox)| {
            if ids.contains(&id) {
                return (id, Some(id));
            }
            let matched = new
                .faces
                .iter()
                .filter(|face| !taken.contains(&face.face_id))
                .filter_map(|face| {
                    let overlap = iou(bbox, face.bbox);
                    (overlap >= min_iou).then_some((overlap, face))
                })
                .max_by(|(iou_a, a), (iou_b, b)| {
                    iou_a
                        .total_cmp(iou_b)
                        .then_with(|| a.score.total_cmp(&b.score))
                })
                .map(|(_, face)| face.face_id);
            taken.extend(matched);
            (id, matched)
        })
        .collect()
}

fn iou(a: RectN, b: RectN) -> f32 {
    let w = (a.x + a.w).min(b.x + b.w) - a.x.max(b.x);
    let h = (a.y + a.h).min(b.y + b.h) - a.y.max(b.y);
    let intersection = w.max(0.0) * h.max(0.0);
    intersection / (a.w * a.h + b.w * b.h - intersection)
}
